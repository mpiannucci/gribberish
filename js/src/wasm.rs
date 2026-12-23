//! wasm-bindgen bindings for `wasm32-unknown-unknown`, loaded through `wasm.mjs`.
//!
//! These mirror the napi-rs bindings in `node.rs` so both builds satisfy the
//! same `index.d.ts`: plain `Array`s where Node returns arrays, `null` for
//! missing optional values, `Date`s for timestamps and camelCase names.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use gribberish::{
  adjust_latitude_values as adjust_latitude_values_core,
  adjust_longitude_values as adjust_longitude_values_core,
  data_message::DataMessage,
  index::parse_index,
  message::{read_message, read_messages, scan_messages},
  message_metadata::{MessageMetadata, scan_message_metadata},
};
use js_sys::{Array, Date, Float64Array, Object, Reflect};
use wasm_bindgen::prelude::*;

fn set(object: &Object, key: &str, value: impl Into<JsValue>) {
  // Defining a property on a fresh plain object cannot fail.
  let _ = Reflect::set(object, &JsValue::from_str(key), &value.into());
}

/// Copy values into a JS `Array` in one pass (via a typed array and
/// `Array.from`) rather than crossing the wasm boundary once per element.
fn number_array(values: &[f64]) -> Array {
  Array::from(Float64Array::from(values).as_ref())
}

fn date(value: DateTime<Utc>) -> Date {
  Date::new(&JsValue::from_f64(value.timestamp_millis() as f64))
}

fn latlng_object(latitude: &[f64], longitude: &[f64]) -> Object {
  let object = Object::new();
  set(&object, "latitude", number_array(latitude));
  set(&object, "longitude", number_array(longitude));
  object
}

#[wasm_bindgen]
pub struct GribMessage {
  inner: DataMessage,
}

#[wasm_bindgen]
impl GribMessage {
  #[wasm_bindgen(js_name = parseFromBuffer)]
  pub fn parse_from_buffer(buffer: &[u8], offset: u32) -> Result<GribMessage, JsError> {
    let message = read_message(buffer, offset as usize)
      .ok_or_else(|| JsError::new("Failed to read GRIB message at offset"))?;
    let message = DataMessage::try_from(&message).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(GribMessage { inner: message })
  }

  #[wasm_bindgen(getter)]
  pub fn key(&self) -> String {
    self.inner.metadata.key.clone()
  }

  #[wasm_bindgen(getter, js_name = varName)]
  pub fn var_name(&self) -> String {
    self.inner.metadata.name.clone()
  }

  #[wasm_bindgen(getter, js_name = varAbbrev)]
  pub fn var_abbrev(&self) -> String {
    self.inner.metadata.var.clone()
  }

  #[wasm_bindgen(getter)]
  pub fn units(&self) -> String {
    self.inner.metadata.units.clone()
  }

  #[wasm_bindgen(getter, js_name = forecastDate)]
  pub fn forecast_date(&self) -> Date {
    date(self.inner.metadata.forecast_date)
  }

  #[wasm_bindgen(getter, js_name = referenceDate)]
  pub fn reference_date(&self) -> Date {
    date(self.inner.metadata.reference_date)
  }

  /// A `Date`, or `null` when the message has no forecast end.
  #[wasm_bindgen(getter, js_name = forecastEndDate)]
  pub fn forecast_end_date(&self) -> JsValue {
    self
      .inner
      .metadata
      .forecast_end_date
      .map_or(JsValue::NULL, |d| date(d).into())
  }

  #[wasm_bindgen(getter)]
  pub fn proj(&self) -> String {
    self.inner.metadata.proj.clone()
  }

  #[wasm_bindgen(getter)]
  pub fn crs(&self) -> String {
    self.inner.metadata.crs.clone()
  }

  /// `{ rows, cols }`.
  #[wasm_bindgen(getter, js_name = gridShape)]
  pub fn grid_shape(&self) -> Object {
    let (rows, cols) = self.inner.metadata.grid_shape;
    let object = Object::new();
    set(&object, "rows", rows as u32);
    set(&object, "cols", cols as u32);
    object
  }

  /// `{ latitude, longitude }`.
  #[wasm_bindgen(getter)]
  pub fn latlng(&self) -> Object {
    let (latitude, longitude) = self.inner.metadata.latlng();
    latlng_object(&latitude, &longitude)
  }

  /// See `GribMessage.latlngAdjusted` in `index.d.ts`.
  #[wasm_bindgen(js_name = latlngAdjusted)]
  pub fn latlng_adjusted(&self, adjust_longitude_range: bool, north_up: Option<bool>) -> Object {
    let (latitude, longitude) = self
      .inner
      .metadata
      .latlng_adjusted(adjust_longitude_range, north_up.unwrap_or(false));
    latlng_object(&latitude, &longitude)
  }

  #[wasm_bindgen(getter, js_name = isRegularGrid)]
  pub fn is_regular_grid(&self) -> bool {
    self.inner.metadata.is_regular_grid
  }

  #[wasm_bindgen(getter, js_name = hasBitmap)]
  pub fn has_bitmap(&self) -> bool {
    self.inner.metadata.has_bitmap
  }

  /// A number, or `null` for non-ensemble messages.
  #[wasm_bindgen(getter, js_name = perturbationNumber)]
  pub fn perturbation_number(&self) -> JsValue {
    self
      .inner
      .metadata
      .perturbation_number
      .map_or(JsValue::NULL, |n| JsValue::from(n as u32))
  }

  /// A number, or `null` for non-ensemble messages.
  #[wasm_bindgen(getter, js_name = numberOfEnsembleMembers)]
  pub fn number_of_ensemble_members(&self) -> JsValue {
    self
      .inner
      .metadata
      .number_of_ensemble_members
      .map_or(JsValue::NULL, |n| JsValue::from(n as u32))
  }

  #[wasm_bindgen(getter)]
  pub fn data(&self) -> Array {
    number_array(&self.inner.data)
  }

  /// See `GribMessage.dataAdjusted` in `index.d.ts`.
  #[wasm_bindgen(js_name = dataAdjusted)]
  pub fn data_adjusted(&self, adjust_longitude_range: bool, north_up: Option<bool>) -> Array {
    let values = self.inner.metadata.projector.adjust_data(
      self.inner.data.clone(),
      adjust_longitude_range,
      north_up.unwrap_or(false),
    );
    number_array(&values)
  }
}

/// See `parseGribIndex` in `index.d.ts`. Returns `GribIndexEntry` objects;
/// absent optional fields are left off.
#[wasm_bindgen(js_name = parseGribIndex)]
pub fn parse_grib_index(data: &str, file_size: Option<f64>) -> Result<Array, JsError> {
  let entries =
    parse_index(data, file_size.map(|s| s as u64)).map_err(|e| JsError::new(&e.to_string()))?;
  Ok(
    entries
      .into_iter()
      .map(|entry| {
        let object = Object::new();
        set(&object, "messageNumber", entry.message_number as u32);
        if let Some(submessage) = entry.submessage {
          set(&object, "submessage", submessage as u32);
        }
        set(&object, "offset", entry.offset as f64);
        if let Some(length) = entry.length {
          set(&object, "length", length as f64);
        }
        if let Some(reference_date) = entry.reference_date {
          set(&object, "referenceDate", date(reference_date));
        }
        if let Some(var) = entry.var {
          set(&object, "var", var);
        }
        if let Some(level) = entry.level {
          set(&object, "level", level);
        }
        if let Some(forecast_time) = entry.forecast_time {
          set(&object, "forecastTime", forecast_time);
        }
        let extra: Array = entry.extra.into_iter().map(JsValue::from).collect();
        set(&object, "extra", extra);
        let keys = Object::new();
        for (key, value) in entry.keys {
          set(&keys, &key, value);
        }
        set(&object, "keys", keys);
        JsValue::from(object)
      })
      .collect(),
  )
}

/// See `adjustLongitudeValues` in `index.d.ts`.
#[wasm_bindgen(js_name = adjustLongitudeValues)]
pub fn adjust_longitude_values(longitudes: Vec<f64>) -> Array {
  number_array(&adjust_longitude_values_core(longitudes))
}

/// See `adjustLatitudeValues` in `index.d.ts`.
#[wasm_bindgen(js_name = adjustLatitudeValues)]
pub fn adjust_latitude_values(latitudes: Vec<f64>) -> Array {
  number_array(&adjust_latitude_values_core(latitudes))
}

#[wasm_bindgen(js_name = parseMessagesFromBuffer)]
pub fn parse_messages_from_buffer(buffer: &[u8]) -> Vec<GribMessage> {
  read_messages(buffer)
    .filter_map(|gm| {
      DataMessage::try_from(&gm)
        .ok()
        .map(|msg| GribMessage { inner: msg })
    })
    .collect()
}

#[wasm_bindgen]
pub struct GribMessageFactory {
  data: Vec<u8>,
  mapping: HashMap<String, (usize, usize)>,
}

#[wasm_bindgen]
impl GribMessageFactory {
  #[wasm_bindgen(js_name = fromBuffer)]
  pub fn from_buffer(buffer: Vec<u8>) -> Self {
    let mapping = scan_messages(&buffer);
    GribMessageFactory {
      data: buffer,
      mapping,
    }
  }

  #[wasm_bindgen(getter, js_name = availableMessages)]
  pub fn available_messages(&self) -> Vec<String> {
    self.mapping.keys().cloned().collect()
  }

  #[wasm_bindgen(js_name = getMessage)]
  pub fn get_message(&self, key: &str) -> Result<GribMessage, JsError> {
    let (_, offset) = self
      .mapping
      .get(key)
      .ok_or_else(|| JsError::new(&format!("Message '{key}' not found")))?;
    let message = read_message(&self.data, *offset)
      .ok_or_else(|| JsError::new("Failed to read GRIB message"))?;
    let message = DataMessage::try_from(&message).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(GribMessage { inner: message })
  }
}

#[wasm_bindgen]
pub struct GribMessageMetadataFactory {
  data: Vec<u8>,
  mapping: HashMap<String, (usize, usize, MessageMetadata)>,
}

#[wasm_bindgen]
impl GribMessageMetadataFactory {
  #[wasm_bindgen(js_name = fromBuffer)]
  pub fn from_buffer(buffer: Vec<u8>) -> Self {
    let mapping = scan_message_metadata(&buffer);
    GribMessageMetadataFactory {
      data: buffer,
      mapping,
    }
  }

  #[wasm_bindgen(getter, js_name = availableMessages)]
  pub fn available_messages(&self) -> Vec<String> {
    self.mapping.keys().cloned().collect()
  }

  #[wasm_bindgen(js_name = getMessage)]
  pub fn get_message(&self, key: &str) -> Result<GribMessage, JsError> {
    let (_, offset, metadata) = self
      .mapping
      .get(key)
      .ok_or_else(|| JsError::new(&format!("Message '{key}' not found")))?;
    let message = read_message(&self.data, *offset)
      .ok_or_else(|| JsError::new("Failed to read GRIB message"))?;
    let data_message =
      DataMessage::try_from((&message, metadata)).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(GribMessage {
      inner: data_message,
    })
  }
}

/// See `decodeZarrChunk` in `index.d.ts`. Returns a `Float64Array`.
#[wasm_bindgen(js_name = decodeZarrChunk)]
pub fn decode_zarr_chunk(
  buffer: &[u8],
  variable: Option<String>,
  adjust_longitude_range: Option<bool>,
  north_up: Option<bool>,
  chunk_shape: Option<Vec<u32>>,
) -> Result<Vec<f64>, JsError> {
  crate::common::decode_zarr_chunk(
    buffer,
    variable.as_deref(),
    adjust_longitude_range.unwrap_or(false),
    north_up.unwrap_or(false),
    chunk_shape.as_deref(),
  )
  .map_err(|e| JsError::new(&e))
}
