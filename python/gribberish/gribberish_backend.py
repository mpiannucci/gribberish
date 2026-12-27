import os
from pathlib import Path

import numpy as np
import xarray as xr
from xarray.backends.common import BackendEntrypoint, BackendArray
from xarray.core import indexing

from gribberish import parse_grib_dataset, parse_grib_array


DATA_VAR_LOCK = xr.backends.locks.SerializableLock()


def _import_obstore():
    try:
        import obstore
    except ModuleNotFoundError as exc:
        if exc.name != "obstore":
            raise
        raise ImportError(
            "The gribberish xarray backend requires obstore. "
            'Install it with: pip install "gribberish[xarray]"'
        ) from exc
    return obstore


def _store_and_path(filename_or_obj, storage_options):
    """Resolve a path or URL to an obstore store rooted at its parent and the
    object name within it.

    A bare local path becomes a ``file://`` URI; remote URLs (``s3://``,
    ``gs://``, ``https://`` …) are passed through. ``storage_options`` are
    forwarded to :func:`obstore.store.from_url` as backend configuration.
    """
    _import_obstore()
    from obstore.store import from_url

    path = os.fspath(filename_or_obj)
    if "://" not in path:
        path = Path(path).resolve().as_uri()
    base, _, name = path.rpartition("/")
    return from_url(base, **storage_options), name


def _iter_leaf_groups(node, prefix=""):
    """Yield the path of every node that actually holds data variables."""
    if node.get("data_vars"):
        yield prefix or "/"
    for name, child in node.get("groups", {}).items():
        child_prefix = f"{prefix}/{name}" if prefix else f"/{name}"
        yield from _iter_leaf_groups(child, child_prefix)


def _iter_all_nodes(node, prefix="/"):
    """Yield (path, node) for the root and every descendant group."""
    yield prefix, node
    for name, child in node.get("groups", {}).items():
        child_prefix = f"{prefix.rstrip('/')}/{name}"
        yield from _iter_all_nodes(child, child_prefix)


def _navigate(tree, group):
    """Descend the tree to the named group (e.g. 'isobar' or 'sfc/accum')."""
    node = tree
    for segment in group.strip("/").split("/"):
        if not segment:
            continue
        node = node.get("groups", {}).get(segment)
        if node is None:
            return None
    return node


def _node_to_dataset(node, filename_or_obj, storage_options):
    coords = {
        name: (coord["dims"], coord["values"], coord["attrs"])
        for name, coord in node.get("coords", {}).items()
    }
    data_vars = {
        name: (
            var["dims"],
            GribberishBackendArray(
                filename_or_obj,
                storage_options=storage_options,
                array_metadata=var["values"],
            ),
            var["attrs"],
        )
        for name, var in node.get("data_vars", {}).items()
    }
    return xr.Dataset(
        data_vars=data_vars, coords=coords, attrs=node.get("attrs", {})
    )


def _read_grib_bytes(store, path, use_index, only_variables, drop_variables):
    """Read the whole file, or — via a sidecar index — only the byte ranges of
    messages the variable filters might keep. Returns the bytes, a map of
    buffer offset -> offset in the real file (None when the file was read
    whole and offsets already match), and whether the ``only_variables``
    filter was pushed down into the index (False without an index)."""
    obstore = _import_obstore()
    if not use_index:
        return obstore.get(store, path).bytes().to_bytes(), None, False

    from gribberish import _index

    # Missing index (FileNotFoundError) or unparseable index (ValueError,
    # including UnicodeDecodeError for non-text impostors like cfgrib's
    # pickled .idx caches) — "auto" falls back to reading the whole file.
    # Anything else is a real error and propagates regardless of mode.
    try:
        entries = _index.fetch_index_entries(store, path, use_index)
    except (FileNotFoundError, ValueError):
        if use_index == "auto":
            return obstore.get(store, path).bytes().to_bytes(), None, False
        raise

    ranges, only_pushed = _index.select_ranges(
        entries, only_variables, drop_variables
    )
    # Small coalesce so the gaps between kept messages — the messages we
    # filtered out — don't get transferred anyway.
    chunks = _index.get_ranges_batched(
        store, path, list(ranges), list(ranges.values()), coalesce=_index.HEADER_BYTES
    )
    file_offsets = {}
    buffer = bytearray()
    for file_offset, chunk in zip(ranges, chunks):
        file_offsets[len(buffer)] = file_offset
        buffer.extend(chunk)
    return bytes(buffer), file_offsets, only_pushed


def _remap_offsets(tree, file_offsets):
    """Rewrite message offsets parsed from the fetched buffer back into
    offsets in the real file, so lazy loading range-reads the right bytes."""
    for _, node in _iter_all_nodes(tree):
        for var in node.get("data_vars", {}).values():
            var["values"]["offsets"] = [
                (file_offsets[offset], size)
                for offset, size in var["values"]["offsets"]
            ]


def _group_error(tree, requested=None):
    available = "\n  - ".join(_iter_leaf_groups(tree))
    if requested is None:
        return (
            "This GRIB file maps to multiple groups (conflicting hypercubes). "
            "Pass group=<name> to open_dataset, or use xarray.open_datatree() to "
            f"open all groups at once.\nAvailable groups:\n  - {available}"
        )
    return f"Group {requested!r} not found.\nAvailable groups:\n  - {available}"


class GribberishBackend(BackendEntrypoint):
    supports_groups = True

    '''
    Custom backend for xarray

    Adapted from https://xarray.pydata.org/en/stable/internals/how-to-add-new-backend.html

    By default the file is split into nested groups by surface type and product
    kind (a variable at multiple level types, or instantaneous vs.
    accumulated/derived/probability products), mirroring the way ``cfgrib``
    breaks a file into multiple datasets. Use ``group=`` to select one, or
    ``xarray.open_datatree`` / ``xarray.open_groups`` to get them all. This
    layout is **content-independent**: a variable lands at the same group path
    (e.g. ``/hag/instant``) in every same-schema file, so multi-file workflows
    line up. Pass ``collapse_groups=True`` to instead fold everything into one
    root dataset where possible (a subgroup appears only when a variable in this
    file actually spans more than one value) — cleaner for a single file, but
    the group path then depends on the file's content.

    Within a group, variables spanning different value sets of the same
    coordinate type get index-suffixed dimensions (``isobar_0``, ``isobar_1``,
    ``time_1``, ``number_1``, ...). The suffix depends only on the value sets
    present in the file — stable across reads and across same-schema files,
    but not across schema changes (e.g. a model upgrade adding a field with a
    new level set). Discover the dimension from the variable
    (``next(d for d in ds[v].dims if d.startswith("isobar"))``) and select by
    coordinate value rather than hardcoding suffixed names; or filter with
    ``only_variables=`` so a single value set remains and the dimension takes
    the plain, suffix-free name.

    ``use_index=`` reads a sidecar index (NOAA wgrib2 ``.idx`` or ECMWF
    open-data ``.index``) instead of downloading the whole file: only the
    messages that may survive the variable filters are fetched, by byte
    range. ``"auto"`` probes the known index names and silently falls back
    to a full read when none is found; an explicit suffix (``".idx"``,
    ``".index"``, ``".inv"``, ...) probes only that name and raises when it
    is missing. (cfgrib's pickled ``*.idx`` cache files are an unrelated
    format and are not supported.)
    '''

    def _parse(self, filename_or_obj, storage_options, drop_variables,
               only_variables, perserve_dims, filter_by_attrs,
               filter_by_variable_attrs, use_index, collapse_groups):
        store, path = _store_and_path(filename_or_obj, storage_options)
        raw_data, file_offsets, only_pushed = _read_grib_bytes(
            store, path, use_index, only_variables, drop_variables
        )
        tree = parse_grib_dataset(
            raw_data,
            drop_variables=drop_variables,
            # When the index selection already enforced only_variables (every
            # requested name matched an index entry), drop it here so the
            # decoded-name parser does not re-filter by a name that may differ
            # from the index's (e.g. index `t` vs. decoded `tmp`).
            only_variables=None if only_pushed else only_variables,
            perserve_dims=perserve_dims,
            filter_by_attrs=filter_by_attrs,
            filter_by_variable_attrs=filter_by_variable_attrs,
            collapse_groups=collapse_groups,
        )
        if file_offsets is not None:
            _remap_offsets(tree, file_offsets)
        return tree

    def open_dataset(
        self,
        filename_or_obj,
        *,
        drop_variables=None,
        group=None,
        storage_options=None,
        only_variables=None,
        perserve_dims=None,
        filter_by_attrs=None,
        filter_by_variable_attrs=None,
        use_index=False,
        collapse_groups=False,
    ):
        storage_options = storage_options or {}
        tree = self._parse(
            filename_or_obj, storage_options, drop_variables, only_variables,
            perserve_dims, filter_by_attrs, filter_by_variable_attrs, use_index,
            collapse_groups,
        )

        has_groups = bool(tree.get("groups"))
        if group in (None, "", "/"):
            if has_groups:
                raise ValueError(_group_error(tree))
            node = tree
        else:
            node = _navigate(tree, group)
            if node is None:
                raise ValueError(_group_error(tree, requested=group))

        return _node_to_dataset(node, filename_or_obj, storage_options)

    def open_groups_as_dict(
        self,
        filename_or_obj,
        *,
        drop_variables=None,
        storage_options=None,
        only_variables=None,
        perserve_dims=None,
        filter_by_attrs=None,
        filter_by_variable_attrs=None,
        use_index=False,
        collapse_groups=False,
    ):
        storage_options = storage_options or {}
        tree = self._parse(
            filename_or_obj, storage_options, drop_variables, only_variables,
            perserve_dims, filter_by_attrs, filter_by_variable_attrs, use_index,
            collapse_groups,
        )
        return {
            path: _node_to_dataset(node, filename_or_obj, storage_options)
            for path, node in _iter_all_nodes(tree)
        }

    def open_datatree(self, filename_or_obj, **kwargs):
        return xr.DataTree.from_dict(
            self.open_groups_as_dict(filename_or_obj, **kwargs)
        )

    open_dataset_parameters = [
        "filename_or_obj",
        "group",
        "drop_variables",
        "only_variables",
        "perserve_dims",
        "filter_by_attrs",
        "filter_by_variable_attrs",
        "use_index",
        "collapse_groups",
        "storage_options",
    ]

    def guess_can_open(self, filename_or_obj):
        try:
            _, ext = os.path.splitext(filename_or_obj)
        except TypeError:
            return False
        return ext.lower() in [".grib", ".grib1", ".grib2"]


class GribberishBackendArray(BackendArray):
    '''
    Custom backend array to support lazy loading of gribberish datasets
    '''

    def __init__(
        self,
        filename_or_obj,
        array_metadata,
        storage_options=None,
        # other backend specific keyword arguments
    ):
        self.filename_or_obj = filename_or_obj
        self.storage_options = storage_options or {}
        self.shape = array_metadata['shape']
        self.offsets = array_metadata['offsets']
        self.dtype = np.dtype(np.float64)
        self.lock = DATA_VAR_LOCK

        # For now, we rely on the builtin indexing support but explicitely
        # set the indexers to be the array itself to utilize the same __getitem__ method
        self.oindex = self
        self.vindex = self

    def __getitem__(
        self, key: xr.core.indexing.ExplicitIndexer
    ) -> np.typing.ArrayLike:
        return indexing.explicit_indexing_adapter(
            key,
            self.shape,
            indexing.IndexingSupport.OUTER_1VECTOR,
            self._raw_indexing_method,
        )

    def _raw_indexing_method(self, key: tuple) -> np.typing.ArrayLike:
        # thread safe method that access to data on disk
        obstore = _import_obstore()
        with self.lock:
            store, path = _store_and_path(self.filename_or_obj, self.storage_options)
            # One ranged read per GRIB message; obstore fetches them in
            # parallel and coalesces nearby ranges into single requests.
            chunks = obstore.get_ranges(
                store,
                path,
                starts=[offset for offset, _ in self.offsets],
                lengths=[size for _, size in self.offsets],
            )

        # Each chunk is the raw bytes of one message; decode the spatial slab.
        arrs = [parse_grib_array(bytes(chunk), 0) for chunk in chunks]

        # Concatentate the flattened arrays, the reshape to the target shape
        data = np.concatenate(arrs)
        data = data.reshape(self.shape)

        # Return the applied index
        return data[key]
