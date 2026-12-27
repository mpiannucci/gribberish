from pathlib import Path

import pytest

xr = pytest.importorskip("xarray")

from gribberish import parse_grib_index
from gribberish import _index

GRIB = Path(__file__).resolve().parents[2] / "test-data" / "gfswave.t18z.atlocn.0p16.f001.grib2"
IDX = GRIB.with_name(GRIB.name + ".idx")

AIFS = Path(__file__).resolve().parents[2] / "test-data" / "aifs-single-t500.grib2"
AIFS_INDEX = AIFS.with_name(AIFS.stem + ".index")


def test_use_index_matches_full_scan():
    """An index file locates every message, and opening through it (index +
    per-message range reads only) yields the identical dataset to downloading
    and scanning the whole file."""
    entries = parse_grib_index(IDX.read_text(), file_size=GRIB.stat().st_size)
    assert len(entries) == 19
    assert (entries[0].var, entries[0].offset, entries[0].length) == ("WIND", 0, 41723)
    assert entries[0].level == "surface"
    assert entries[0].forecast_time == "1 hour fcst"
    # Offsets and inferred lengths tile the file exactly.
    assert entries[-1].offset + entries[-1].length == GRIB.stat().st_size

    kwargs = dict(
        engine="gribberish",
        only_variables=["wind", "htsgw"],
        collapse_groups=True,
    )
    full = xr.open_dataset(str(GRIB), **kwargs)
    via_index = xr.open_dataset(str(GRIB), use_index=".idx", **kwargs)
    xr.testing.assert_identical(full, via_index)

    # Without a sidecar: an explicit suffix demands one, "auto" falls back,
    # and anything else (e.g. True) is rejected.
    no_idx = GRIB.with_name("multi_1.at_10m.t12z.f147.grib2")
    with pytest.raises(FileNotFoundError, match="No index file"):
        xr.open_dataset(str(no_idx), engine="gribberish", use_index=".idx")
    xr.open_dataset(
        str(no_idx), engine="gribberish", use_index="auto", collapse_groups=True
    )
    with pytest.raises(ValueError, match="use_index must be"):
        xr.open_dataset(str(no_idx), engine="gribberish", use_index=True)


def test_use_index_only_variables_accepts_decoded_name():
    """The ECMWF index names the temperature field ``t``; gribberish decodes it
    as ``tmp``. Filtering by the *decoded* name must work: ``select_ranges``
    finds no ``tmp`` entry so it keeps the message for the decoded-name parser,
    which then filters it. The result matches a plain full scan."""
    plain = xr.open_dataset(str(AIFS), collapse_groups=True)
    ds = xr.open_dataset(
        str(AIFS),
        engine="gribberish",
        use_index=".index",
        only_variables=["tmp"],
        collapse_groups=True,
    )
    assert set(ds.data_vars) == {"tmp"}
    xr.testing.assert_identical(ds, plain)


def test_use_index_only_variables_accepts_index_name():
    """Filtering by the *index* name (``t``) pushes the filter down to the byte
    ranges; the decoded variable is still ``tmp``. The result matches a plain
    full scan."""
    plain = xr.open_dataset(str(AIFS), collapse_groups=True)
    ds = xr.open_dataset(
        str(AIFS),
        engine="gribberish",
        use_index=".index",
        only_variables=["t"],
        collapse_groups=True,
    )
    assert set(ds.data_vars) == {"tmp"}
    xr.testing.assert_identical(ds, plain)


def test_select_ranges_only_pushed():
    """Unit check of the pushdown rule: ``only_pushed`` is True only when every
    requested name matches an index entry. The ECMWF fixture's index var is
    ``t``; ``["t"]`` pushes down, ``["tmp"]`` (a decoded-only name) does not and
    keeps every entry for the decoded-name parser. The NOAA fixture's index vars
    match ``["wind", "htsgw"]`` case-insensitively, so it pushes down."""
    ecmwf = parse_grib_index(AIFS_INDEX.read_text(), file_size=None)
    all_ranges = {e.offset: e.length for e in ecmwf}

    ranges, pushed = _index.select_ranges(ecmwf, ["t"], None)
    assert pushed is True
    assert ranges == all_ranges

    ranges, pushed = _index.select_ranges(ecmwf, ["tmp"], None)
    assert pushed is False
    assert ranges == all_ranges

    noaa = parse_grib_index(IDX.read_text(), file_size=GRIB.stat().st_size)
    _, pushed = _index.select_ranges(noaa, ["wind", "htsgw"], None)
    assert pushed is True
