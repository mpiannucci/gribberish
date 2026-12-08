use gribberish::message::Message;

/// Decode one GRIB message the way the `gribberish` Zarr codec does. Shared by
/// the Node and wasm `decodeZarrChunk` bindings.
pub(crate) fn decode_zarr_chunk(
  buffer: &[u8],
  variable: Option<&str>,
  adjust_longitude_range: bool,
  north_up: bool,
) -> Result<Vec<f64>, String> {
  let message = Message::from_data(buffer, 0).ok_or("Failed to read GRIB message")?;
  let projector = || {
    message
      .latlng_projector()
      .map_err(|e| format!("Failed to build projection: {e}"))
  };

  match variable {
    Some(coord @ ("latitude" | "longitude")) => {
      let (lat, lng) = projector()?.lat_lng_adjusted(adjust_longitude_range, north_up);
      Ok(if coord == "latitude" { lat } else { lng })
    }
    _ => {
      let values = message
        .data()
        .map_err(|e| format!("Failed to decode GRIB data: {e}"))?;
      // The projector decides eligibility for both adjustments so data and
      // coordinates stay aligned; build it only when needed.
      if adjust_longitude_range || north_up {
        Ok(projector()?.adjust_data(values, adjust_longitude_range, north_up))
      } else {
        Ok(values)
      }
    }
  }
}
