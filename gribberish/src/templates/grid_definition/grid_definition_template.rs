use std::collections::HashMap;

use crate::{error::GribberishError, utils::iter::projection::LatLngProjection};

pub trait GridDefinitionTemplate {
    fn proj_string(&self) -> String;
    fn proj_name(&self) -> String;
    fn proj_params(&self) -> HashMap<String, f64>;
    fn crs(&self) -> String;
    fn grid_point_count(&self) -> usize;
    fn is_regular_grid(&self) -> bool;
    fn y_count(&self) -> usize;
    fn x_count(&self) -> usize;
    /// Builds the coordinate projector for this grid. Fails when the grid's
    /// projection parameters are invalid, its first grid point cannot be
    /// projected or it has more points than a message can hold, since no
    /// coordinates can be derived in any of these cases.
    fn projector(&self) -> Result<LatLngProjection, GribberishError>;
}

/// A GRIB2 message counts its grid points in four octets, so a grid with more points is
/// malformed. Checked before anything is allocated for the coordinates of every point.
pub(crate) fn check_grid_size(x_count: usize, y_count: usize) -> Result<(), GribberishError> {
    match x_count.checked_mul(y_count) {
        Some(points) if points <= u32::MAX as usize => Ok(()),
        _ => Err(GribberishError::GridTemplateError(format!(
            "A grid of {x_count} by {y_count} points has too many points"
        ))),
    }
}
