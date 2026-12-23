use std::collections::HashMap;
use std::convert::TryFrom;

use gribberish::message::Message;
use gribberish::message_metadata::{scan_message_metadata, MessageMetadata};
use gribberish::templates::product::product_template::WavePeriodRange;
use numpy::{PyArray, PyArray1};
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDateTime, PyList, PyTzInfo};

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct GribMessageMetadata {
    inner: MessageMetadata,
}

#[pymethods]
impl GribMessageMetadata {
    #[getter]
    fn message_size(&self) -> usize {
        self.inner.message_size
    }

    #[getter]
    fn var_name(&self) -> &str {
        self.inner.name.as_str()
    }

    #[getter]
    fn var_abbrev(&self) -> &str {
        self.inner.var.as_str()
    }

    #[getter]
    fn units(&self) -> &str {
        self.inner.units.as_str()
    }

    #[getter]
    fn generating_process(&self) -> String {
        self.inner.generating_process.to_string()
    }

    #[getter]
    fn statistical_process(&self) -> Option<String> {
        self.inner
            .statistical_process
            .clone()
            .map(|p| p.to_string())
    }

    #[getter]
    fn level_type(&self) -> String {
        self.inner.first_fixed_surface_type.to_string()
    }

    #[getter]
    fn level_value(&self) -> Option<f64> {
        self.inner.first_fixed_surface_value
    }

    #[getter]
    fn perturbation_number(&self) -> Option<u8> {
        self.inner.perturbation_number
    }

    /// Inclusive `(lower, upper)` wave period range in seconds for period-banded
    /// wave fields (templates 4.103 and 4.104), or `None` for any other product.
    #[getter]
    fn wave_period_range(&self) -> Option<WavePeriodRange> {
        self.inner.wave_period_range
    }

    #[getter]
    fn reference_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDateTime>> {
        // Dates are UTC; a None tzinfo would convert to machine-local naive time
        let utc = PyTzInfo::utc(py)?;
        PyDateTime::from_timestamp(py, self.inner.reference_date.timestamp() as f64, Some(&utc))
    }

    #[getter]
    fn forecast_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDateTime>> {
        let utc = PyTzInfo::utc(py)?;
        PyDateTime::from_timestamp(py, self.inner.forecast_date.timestamp() as f64, Some(&utc))
    }

    #[getter]
    fn forecast_date_end<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyDateTime>>> {
        if let Some(forecast_end_date) = self.inner.forecast_end_date {
            let utc = PyTzInfo::utc(py)?;
            let timestamp =
                PyDateTime::from_timestamp(py, forecast_end_date.timestamp() as f64, Some(&utc))?;
            Ok(Some(timestamp))
        } else {
            Ok(None)
        }
    }

    #[getter]
    fn proj(&self) -> &str {
        self.inner.proj.as_str()
    }

    #[getter]
    fn crs(&self) -> &str {
        self.inner.crs.as_str()
    }

    #[getter]
    fn is_regular_grid(&self) -> bool {
        self.inner.is_regular_grid
    }

    #[getter]
    fn grid_shape(&self) -> (usize, usize) {
        self.inner.grid_shape
    }

    #[getter]
    fn array_len(&self) -> usize {
        self.inner.data_point_count()
    }

    #[getter]
    fn spatial_dims<'py>(&self, _py: Python<'py>) -> Vec<String> {
        if self.inner.is_regular_grid {
            vec!["latitude".into(), "longitude".into()]
        } else {
            vec!["y".into(), "x".into()]
        }
    }

    #[getter]
    fn non_spatial_dims<'py>(&self, _py: Python<'py>) -> Vec<String> {
        if self.inner.first_fixed_surface_type.is_single_level() {
            vec!["time".into()]
        } else {
            vec![
                "time".into(),
                self.inner.first_fixed_surface_type.coordinate_name().into(),
            ]
        }
    }

    #[getter]
    fn dims<'py>(&self, py: Python<'py>) -> Vec<String> {
        let mut other_dims = self.non_spatial_dims(py);
        other_dims.append(&mut self.spatial_dims(py));
        other_dims
    }

    #[getter]
    fn dims_key<'py>(&self, py: Python<'py>) -> String {
        self.dims(py).join(":")
    }

    #[getter]
    fn non_dims_key<'py>(&self, py: Python<'py>) -> String {
        format!(
            "{var_name}:{non_dims}",
            var_name = self.inner.var.to_lowercase(),
            non_dims = self.non_spatial_dims(py).join(":")
        )
    }

    #[pyo3(signature = (adjust_longitude_range=false, north_up=false))]
    fn latlng<'py>(
        &self,
        py: Python<'py>,
        adjust_longitude_range: bool,
        north_up: bool,
    ) -> (Bound<'py, PyArray1<f64>>, Bound<'py, PyArray1<f64>>) {
        let (lat, lng) = py.detach(|| self.inner.latlng_adjusted(adjust_longitude_range, north_up));
        (PyArray::from_vec(py, lat), PyArray::from_vec(py, lng))
    }

    /// The lengths of the two arrays `latlng` returns, without computing them.
    #[getter]
    fn latlng_lengths(&self) -> (usize, usize) {
        self.inner.projector.lat_lng_lengths()
    }

    fn xy<'py>(&self, py: Python<'py>) -> (Bound<'py, PyArray1<f64>>, Bound<'py, PyArray1<f64>>) {
        let (x, y) = self.inner.xy();
        (PyArray::from_vec(py, x), PyArray::from_vec(py, y))
    }
}

#[pyclass]
pub struct GribMessage {
    /// The bytes of this message alone
    raw_data: Vec<u8>,
    #[pyo3(get)]
    pub metadata: GribMessageMetadata,
}

#[pymethods]
impl GribMessage {
    fn data<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<f64>>> {
        parse_grib_array(py, &self.raw_data, 0, false, false, None)
    }
}

/// Decode one message. When `expected_len` is given, a message with any other number of
/// grid points raises a `ValueError` before it is decoded, so that a small message
/// claiming a huge grid cannot exhaust memory.
#[pyfunction]
#[pyo3(signature = (data, offset, adjust_longitude_range=false, north_up=false, expected_len=None))]
pub fn parse_grib_array<'py>(
    py: Python<'py>,
    data: &[u8],
    offset: usize,
    adjust_longitude_range: bool,
    north_up: bool,
    expected_len: Option<usize>,
) -> PyResult<Bound<'py, PyArray1<f64>>> {
    // `data` borrows an immutable `bytes`, so other threads can run while it is decoded.
    let values =
        py.detach(|| decode_values(data, offset, adjust_longitude_range, north_up, expected_len))?;
    Ok(PyArray::from_vec(py, values))
}

fn decode_values(
    data: &[u8],
    offset: usize,
    adjust_longitude_range: bool,
    north_up: bool,
    expected_len: Option<usize>,
) -> PyResult<Vec<f64>> {
    let message = Message::from_data(data, offset)
        .ok_or_else(|| PyTypeError::new_err("Failed to read GRIB message"))?;
    if let Some(expected) = expected_len {
        let count = message
            .grid_point_count()
            .map_err(|e| PyTypeError::new_err(format!("Failed to size GRIB data: {e}")))?;
        if count != expected {
            return Err(PyValueError::new_err(format!(
                "GRIB message holds {count} grid points, but {expected} were expected"
            )));
        }
    }
    let values = message
        .data()
        .map_err(|e| PyTypeError::new_err(format!("Failed to decode GRIB data: {e}")))?;
    // The projector decides eligibility for both adjustments so data and
    // coordinates stay aligned; each is a no-op on ineligible grids. Build the
    // projector only when at least one is requested.
    if adjust_longitude_range || north_up {
        let projector = message
            .latlng_projector()
            .map_err(|e| PyTypeError::new_err(format!("Failed to build projection: {e}")))?;
        Ok(projector.adjust_data(values, adjust_longitude_range, north_up))
    } else {
        Ok(values)
    }
}

/// Wrap a global 0–360° longitude coordinate to a monotonic −180…180° axis,
/// matching the data roll the codec applies. A no-op for grids that don't span
/// the globe.
#[pyfunction]
pub fn adjust_longitude_values(py: Python<'_>, longitudes: Vec<f64>) -> Bound<'_, PyArray1<f64>> {
    PyArray::from_vec(py, gribberish::adjust_longitude_values(longitudes))
}

/// Reverse an ascending (south-first) 1-D latitude coordinate to a descending
/// north-first axis, matching the row flip the codec applies to each data chunk
/// when ``north_up`` is set. A no-op for an axis that already runs north-to-south.
#[pyfunction]
pub fn adjust_latitude_values(py: Python<'_>, latitudes: Vec<f64>) -> Bound<'_, PyArray1<f64>> {
    PyArray::from_vec(py, gribberish::adjust_latitude_values(latitudes))
}

#[pyfunction]
pub fn parse_grib_message_metadata(data: &[u8], offset: usize) -> PyResult<GribMessageMetadata> {
    let message = Message::from_data(data, offset)
        .ok_or_else(|| PyTypeError::new_err("Failed to read GRIB message"))?;
    let metadata = MessageMetadata::try_from(&message)
        .map_err(|e| PyTypeError::new_err(format!("Failed to parse metadata: {e}")))?;
    Ok(GribMessageMetadata { inner: metadata })
}

#[pyfunction]
pub fn parse_grib_message(data: &[u8], offset: usize) -> PyResult<GribMessage> {
    match Message::from_data(data, offset) {
        Some(m) => {
            let metadata = MessageMetadata::try_from(&m)
                .map_err(|e| PyTypeError::new_err(format!("Failed to parse metadata: {e}")))?;
            Ok(GribMessage {
                raw_data: data[offset..offset + m.len()].to_vec(),
                metadata: GribMessageMetadata { inner: metadata },
            })
        }
        None => Err(PyTypeError::new_err("Failed to read GribMessage")),
    }
}

#[pyfunction]
#[pyo3(signature = (data, drop_variables=None))]
pub fn parse_grib_mapping<'py>(
    py: Python<'py>,
    data: &[u8],
    drop_variables: Option<Bound<'py, PyList>>,
) -> HashMap<String, (usize, usize, GribMessageMetadata)> {
    let drop_variables = if let Some(drop_variables) = drop_variables {
        drop_variables
            .iter()
            .map(|d| d.to_string().to_lowercase())
            .collect::<Vec<String>>()
    } else {
        Vec::new()
    };

    py.detach(|| scan_message_metadata(data))
        .into_iter()
        .filter_map(|(k, v)| {
            let message: GribMessageMetadata = GribMessageMetadata { inner: v.2 };

            if drop_variables.contains(&message.var_name().to_lowercase()) {
                None
            } else {
                Some((k.clone(), (v.0, v.1, message)))
            }
        })
        .collect()
}
