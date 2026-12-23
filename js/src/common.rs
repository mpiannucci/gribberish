use gribberish::message::Message;

/// Decode one GRIB message the way the `gribberish` Zarr codec does. Shared by
/// the Node and wasm `decodeZarrChunk` bindings.
///
/// A message that does not fill `shape`, when that is given, is rejected before it is
/// decoded, so that a small message claiming a huge grid cannot exhaust the memory of the
/// process.
pub(crate) fn decode_zarr_chunk(
  buffer: &[u8],
  variable: Option<&str>,
  adjust_longitude_range: bool,
  north_up: bool,
  shape: Option<&[u32]>,
) -> Result<Vec<f64>, String> {
  let message = Message::from_data(buffer, 0).ok_or("Failed to read GRIB message")?;
  let projector = || {
    message
      .latlng_projector()
      .map_err(|e| format!("Failed to build projection: {e}"))
  };

  let check_length = |length: usize| {
    let Some(shape) = shape else {
      return Ok(());
    };
    let expected = shape.iter().map(|&n| n as f64).product::<f64>();
    if expected == length as f64 {
      return Ok(());
    }
    Err(format!(
      "GRIB message decoded to {length} values, but the chunk shape [{}] holds {expected}",
      shape
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
    ))
  };

  match variable {
    Some(coord @ ("latitude" | "longitude")) => {
      let projector = projector()?;
      let (lat_length, lng_length) = projector.lat_lng_lengths();
      check_length(if coord == "latitude" {
        lat_length
      } else {
        lng_length
      })?;
      let (lat, lng) = projector.lat_lng_adjusted(adjust_longitude_range, north_up);
      Ok(if coord == "latitude" { lat } else { lng })
    }
    _ => {
      let length = message
        .grid_point_count()
        .map_err(|e| format!("Failed to size GRIB data: {e}"))?;
      check_length(length)?;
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
