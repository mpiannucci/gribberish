use std::collections::HashMap;

use itertools::Itertools;
use mappers::{Projection, ProjectionError};

use crate::utils::projections::{
    lambert_conformal::LambertConformal, mercator::Mercator,
    polar_stereographic::PolarStereographic,
};

#[derive(Clone, Debug)]
pub struct PlateCareeProjection {
    pub latitudes: RegularCoordinateIterator,
    pub longitudes: RegularCoordinateIterator,
    pub projection_name: String,
    pub projection_params: HashMap<String, f64>,
}

/// The projections a GRIB2 grid definition template can put behind a projected
/// grid. Callers go through [`GridProjection::project`] and
/// [`GridProjection::inverse_project`] and never learn which one it holds.
#[derive(Clone, Copy, Debug)]
pub enum GridProjection {
    LambertConformalConic(LambertConformal),
    PolarStereographic(PolarStereographic),
    Mercator(Mercator),
}

impl GridProjection {
    pub fn project(&self, lon: f64, lat: f64) -> Result<(f64, f64), ProjectionError> {
        match self {
            GridProjection::LambertConformalConic(p) => p.project(lon, lat),
            GridProjection::PolarStereographic(p) => p.project(lon, lat),
            GridProjection::Mercator(p) => p.project(lon, lat),
        }
    }

    pub fn inverse_project(&self, x: f64, y: f64) -> Result<(f64, f64), ProjectionError> {
        match self {
            GridProjection::LambertConformalConic(p) => p.inverse_project(x, y),
            GridProjection::PolarStereographic(p) => p.inverse_project(x, y),
            GridProjection::Mercator(p) => p.inverse_project(x, y),
        }
    }
}

/// A grid whose coordinates are regular in projected metres, with latitude and
/// longitude recovered by inverse projection.
#[derive(Clone, Debug)]
pub struct ProjectedGrid {
    pub x: RegularCoordinateIterator,
    pub y: RegularCoordinateIterator,
    pub projection: GridProjection,
    pub projection_name: String,
    pub projection_params: HashMap<String, f64>,
}

impl ProjectedGrid {
    /// Latitude and longitude of every point, row by row.
    ///
    /// A point the projection cannot invert (e.g. mappers' `InverseProjectionImpossible`)
    /// becomes NaN rather than panicking, so the arrays keep the grid's shape. A panic
    /// here aborts the host process in the JS bindings.
    fn lat_lng(&self) -> (Vec<f64>, Vec<f64>) {
        // Match on the projection once rather than for every point.
        match &self.projection {
            GridProjection::LambertConformalConic(p) => self.inverse_project_points(p),
            GridProjection::PolarStereographic(p) => self.inverse_project_points(p),
            GridProjection::Mercator(p) => {
                // Rows are parallels and columns are meridians, so there is only one
                // latitude and one longitude to work out for each.
                let row: Vec<f64> = self
                    .x
                    .coordinates()
                    .map(|x| p.inverse_longitude(x))
                    .collect();
                let mut lats = Vec::with_capacity(self.x.count * self.y.count);
                let mut lngs = Vec::with_capacity(self.x.count * self.y.count);
                for y in self.y.coordinates() {
                    let lat = p.inverse_latitude(y);
                    // Both coordinates are NaN where either is invalid.
                    for &lng in &row {
                        let valid = lat.is_finite() && lng.is_finite();
                        lats.push(if valid { lat } else { f64::NAN });
                        lngs.push(if valid { lng } else { f64::NAN });
                    }
                }
                (lats, lngs)
            }
        }
    }

    fn inverse_project_points(&self, projection: &impl Projection) -> (Vec<f64>, Vec<f64>) {
        let columns: Vec<f64> = self.x.coordinates().collect();
        let mut lats = vec![0.0; self.x.count * self.y.count];
        let mut lngs = vec![0.0; self.x.count * self.y.count];
        if columns.is_empty() {
            return (lats, lngs);
        }
        let rows = lats
            .chunks_exact_mut(columns.len())
            .zip(lngs.chunks_exact_mut(columns.len()));
        for (y, (lats, lngs)) in self.y.coordinates().zip(rows) {
            for ((&x, lat), lng) in columns.iter().zip(lats).zip(lngs) {
                (*lng, *lat) = projection
                    .inverse_project(x, y)
                    .unwrap_or((f64::NAN, f64::NAN));
            }
        }
        (lats, lngs)
    }
}

#[derive(Clone, Debug)]
pub enum LatLngProjection {
    PlateCaree(PlateCareeProjection),
    Projected(ProjectedGrid),
}

impl LatLngProjection {
    pub fn is_regular_latlng_grid(&self) -> bool {
        match self {
            LatLngProjection::PlateCaree(_) => true,
            LatLngProjection::Projected(_) => false,
        }
    }

    pub fn lat_lng(&self) -> (Vec<f64>, Vec<f64>) {
        match self {
            LatLngProjection::PlateCaree(projection) => {
                let lats: Vec<f64> = projection.latitudes.clone().collect();
                let lon_start = projection.longitudes.start;
                let lngs: Vec<f64> = projection
                    .longitudes
                    .clone()
                    .map(|lon| {
                        // Normalize to 0..360 range for grids that wrap around the globe
                        // (consistent with GRIB1 handling in grid_description.rs)
                        if lon >= 360.0 {
                            lon - 360.0
                        } else if lon < 0.0 && lon_start >= 0.0 {
                            lon + 360.0
                        } else {
                            lon
                        }
                    })
                    .collect();
                (lats, lngs)
            }
            LatLngProjection::Projected(projection) => projection.lat_lng(),
        }
    }

    /// Columns to roll this projection's longitude axis (and matching data) left
    /// so longitudes run monotonically over `[-180, 180)`, or `None` for
    /// projected/ineligible grids (callers no-op). See [`wrap_roll`] for the
    /// eligibility rules and how the roll is chosen.
    fn longitude_wrap_roll(&self) -> Option<usize> {
        match self {
            // For a regular grid `x` is the 1-D longitude axis of `lat_lng`; for a
            // projected grid it is the full flattened field, which is never
            // eligible, so short-circuit it.
            LatLngProjection::PlateCaree(_) => wrap_roll(&self.x()),
            LatLngProjection::Projected(_) => None,
        }
    }

    /// Whether rows must be reversed to put the northern-most row first, read
    /// off the sign of the row-axis step: positive means the axis ascends, so
    /// row 0 is the southern-most. The row axis is latitude for a regular grid
    /// and projected `y` for a projected grid (Lambert Conformal, Mercator,
    /// polar stereographic), whose latitude is a 2-D field.
    fn needs_north_up_flip(&self) -> bool {
        match self {
            LatLngProjection::PlateCaree(p) => p.latitudes.step > 0.0,
            LatLngProjection::Projected(p) => p.y.step > 0.0,
        }
    }

    /// How many values [`lat_lng`](Self::lat_lng) returns for the latitude and the
    /// longitude, without working them out.
    pub fn lat_lng_lengths(&self) -> (usize, usize) {
        let (ny, nx) = self.dims();
        match self {
            LatLngProjection::PlateCaree(_) => (ny, nx),
            LatLngProjection::Projected(_) => (ny * nx, ny * nx),
        }
    }

    /// Grid dimensions as `(ny, nx)` for the row-major layout shared by the
    /// decoded data and the flattened coordinate fields.
    fn dims(&self) -> (usize, usize) {
        match self {
            LatLngProjection::PlateCaree(p) => (p.latitudes.count, p.longitudes.count),
            LatLngProjection::Projected(p) => (p.y.count, p.x.count),
        }
    }

    /// Like [`lat_lng`](Self::lat_lng), but with the opt-in adjustments
    /// applied: `adjust_longitude_range` wraps an eligible near-global grid's
    /// longitudes to a monotonic `[-180, 180)` (see [`adjust_longitude_values`]);
    /// `north_up` reorders rows so the 0th row is the northern-most. Each flag
    /// is a no-op (identical to `lat_lng`) when the grid is not eligible.
    pub fn lat_lng_adjusted(
        &self,
        adjust_longitude_range: bool,
        north_up: bool,
    ) -> (Vec<f64>, Vec<f64>) {
        let (mut lats, mut lngs) = self.lat_lng();
        // Same eligibility gate as the data-side roll in `adjust_data_longitude`,
        // so the coordinate and data adjustments stay aligned.
        if adjust_longitude_range && self.longitude_wrap_roll().is_some() {
            lngs = adjust_longitude_values(lngs);
        }
        if north_up {
            match self {
                // Regular grid: 1-D latitude axis; longitudes are unaffected.
                LatLngProjection::PlateCaree(_) => lats = adjust_latitude_values(lats),
                // Projected: lat/lng are flattened ny × nx fields; row-flip both.
                LatLngProjection::Projected(_) => {
                    lats = self.adjust_data_north_up(lats, true);
                    lngs = self.adjust_data_north_up(lngs, true);
                }
            }
        }
        (lats, lngs)
    }

    /// Apply the same longitude wrap as [`lat_lng_adjusted`](Self::lat_lng_adjusted)
    /// to a decoded data buffer laid out row-major as `ny × nx` (latitude-major,
    /// longitude fastest), rolling its columns so it stays aligned with the
    /// wrapped longitude coordinates. A no-op when `adjust` is false or the grid
    /// is not eligible.
    pub fn adjust_data_longitude(&self, mut data: Vec<f64>, adjust: bool) -> Vec<f64> {
        if !adjust {
            return data;
        }
        if let (LatLngProjection::PlateCaree(_), Some(roll)) = (self, self.longitude_wrap_roll()) {
            let (ny, nx) = self.dims();
            rotate_rows_left(&mut data, ny, nx, roll);
        }
        data
    }

    /// Reorder a decoded row-major `ny × nx` data buffer so the northern-most
    /// row comes first, keeping it aligned with the coordinates from
    /// [`lat_lng_adjusted`](Self::lat_lng_adjusted). A no-op when `north_up` is
    /// false or the grid is already north-first.
    pub fn adjust_data_north_up(&self, mut data: Vec<f64>, north_up: bool) -> Vec<f64> {
        if !north_up || !self.needs_north_up_flip() {
            return data;
        }
        let (ny, nx) = self.dims();
        reverse_rows(&mut data, ny, nx);
        data
    }

    /// Apply both opt-in data adjustments:
    /// [`adjust_data_longitude`](Self::adjust_data_longitude), then
    /// [`adjust_data_north_up`](Self::adjust_data_north_up). Matches the
    /// coordinates from [`lat_lng_adjusted`](Self::lat_lng_adjusted) called
    /// with the same flags.
    pub fn adjust_data(
        &self,
        data: Vec<f64>,
        adjust_longitude_range: bool,
        north_up: bool,
    ) -> Vec<f64> {
        let data = self.adjust_data_longitude(data, adjust_longitude_range);
        self.adjust_data_north_up(data, north_up)
    }

    pub fn x(&self) -> Vec<f64> {
        match self {
            LatLngProjection::PlateCaree(projection) => {
                let lon_start = projection.longitudes.start;
                projection
                    .longitudes
                    .clone()
                    .map(|lon| {
                        // Normalize to 0..360 range for grids that wrap around the globe
                        if lon >= 360.0 {
                            lon - 360.0
                        } else if lon < 0.0 && lon_start >= 0.0 {
                            lon + 360.0
                        } else {
                            lon
                        }
                    })
                    .collect()
            }
            LatLngProjection::Projected(projection) => projection.x.clone().collect(),
        }
    }

    pub fn y(&self) -> Vec<f64> {
        match self {
            LatLngProjection::PlateCaree(projection) => projection.latitudes.clone().collect(),
            LatLngProjection::Projected(projection) => projection.y.clone().collect(),
        }
    }

    /// Converts a point in the grid's native coordinates (projected metres, or
    /// lng/lat degrees for a plate carree grid) to `(lat, lng)`. A point the
    /// projection cannot invert is `(NaN, NaN)`.
    pub fn project_xy(&self, x: f64, y: f64) -> (f64, f64) {
        match self {
            LatLngProjection::PlateCaree(_) => (y, x),
            LatLngProjection::Projected(projection) => {
                let (lng, lat) = projection
                    .projection
                    .inverse_project(x, y)
                    .unwrap_or((f64::NAN, f64::NAN));
                (lat, lng)
            }
        }
    }

    /// Converts `(lat, lng)` to the grid's native `(x, y)` coordinates
    /// (projected metres, or lng/lat degrees for a plate carree grid). A point
    /// the projection cannot represent is `(NaN, NaN)`.
    pub fn project_latlng(&self, lat: f64, lng: f64) -> (f64, f64) {
        match self {
            LatLngProjection::PlateCaree(_) => (lng, lat),
            LatLngProjection::Projected(projection) => projection
                .projection
                .project(lng, lat)
                .unwrap_or((f64::NAN, f64::NAN)),
        }
    }

    pub fn bbox(&self) -> (f64, f64, f64, f64) {
        match self {
            LatLngProjection::PlateCaree(_) | LatLngProjection::Projected(_) => {
                // Use lat_lng() to get normalized coordinates
                // Points that failed to project are NaN; skip them so they don't
                // poison the extent. An extent with no valid points is all NaN.
                let (lat, lng) = self.lat_lng();
                let extent = |values: Vec<f64>| {
                    values
                        .into_iter()
                        .filter(|v| !v.is_nan())
                        .minmax_by(|a, b| a.total_cmp(b))
                        .into_option()
                        .unwrap_or((f64::NAN, f64::NAN))
                };
                let (min_lat, max_lat) = extent(lat);
                let (min_lng, max_lng) = extent(lng);
                (min_lng, min_lat, max_lng, max_lat)
            }
        }
    }

    pub fn latlng_start(&self) -> (f64, f64) {
        match self {
            LatLngProjection::PlateCaree(projection) => {
                (projection.latitudes.start, projection.longitudes.start)
            }
            LatLngProjection::Projected(projection) => {
                self.project_xy(projection.x.start, projection.y.start)
            }
        }
    }

    pub fn latlng_end(&self) -> (f64, f64) {
        match self {
            LatLngProjection::PlateCaree(projection) => {
                (projection.latitudes.end, projection.longitudes.end)
            }
            LatLngProjection::Projected(projection) => {
                self.project_xy(projection.x.end, projection.y.end)
            }
        }
    }

    pub fn proj_name(&self) -> String {
        match self {
            LatLngProjection::PlateCaree(projection) => projection.projection_name.clone(),
            LatLngProjection::Projected(projection) => projection.projection_name.clone(),
        }
    }

    pub fn proj_params(&self) -> HashMap<String, f64> {
        match self {
            LatLngProjection::PlateCaree(projection) => projection.projection_params.clone(),
            LatLngProjection::Projected(projection) => projection.projection_params.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RegularCoordinateIterator {
    start: f64,
    step: f64,
    end: f64,
    current_index: usize,
    count: usize,
}

impl RegularCoordinateIterator {
    pub fn new(start: f64, step: f64, count: usize) -> Self {
        Self {
            start,
            step,
            end: start + (step * count.saturating_sub(1) as f64),
            current_index: 0,
            count,
        }
    }

    /// Every coordinate, wherever this iterator has got to.
    fn coordinates(&self) -> impl Iterator<Item = f64> {
        let (start, step) = (self.start, self.step);
        (0..self.count).map(move |index| start + step * index as f64)
    }
}

impl Iterator for RegularCoordinateIterator {
    type Item = f64;
    fn next(&mut self) -> Option<Self::Item> {
        if self.count == 0 || self.current_index == self.count {
            return None;
        }

        // Grab the head
        let coordinate = self.start + self.step * self.current_index as f64;

        // Increment the iterator
        self.current_index += 1;

        Some(coordinate)
    }
}

/// Wrap a longitude given in `[0, 360)` into `[-180, 180)`. The antimeridian
/// (exactly 180°) maps to -180.
fn wrap_longitude(lon: f64) -> f64 {
    if lon >= 180.0 {
        lon - 360.0
    } else {
        lon
    }
}

/// For an ascending, near-global `[0, 360)` longitude axis, the number of
/// columns to rotate left so the wrapped `[-180, 180)` axis is monotonic.
///
/// Returns `None` (callers should no-op) unless the axis spans ~360° with an
/// ascending step. The roll is the index of the column nearest the antimeridian
/// from the east (the most-negative wrapped longitude); a grid that already
/// starts at 180° rolls by `0` (relabel only, no data move). The step is read
/// off the first two samples, so this works on either a projector's longitude
/// axis or an already-materialized longitude coordinate.
///
/// The logic to determine whether this should be applied mirrors GDAL's
/// `GRIB_ADJUST_LONGITUDE_RANGE` "split & swap" option.
fn wrap_roll(lons: &[f64]) -> Option<usize> {
    let nx = lons.len();
    if nx < 2 {
        return None;
    }
    // Regular ascending grid only; descending-longitude grids are out of scope.
    let dx = lons[1] - lons[0];
    if dx <= 0.0 {
        return None;
    }
    // Near-global: the columns must densely cover ~360°, within a quarter cell
    // (GDAL's tolerance). Excludes regional subsets and overlapping/duplicated
    // wrap-around columns (e.g. a grid carrying both 0° and 360°).
    if (dx * nx as f64 - 360.0).abs() >= dx / 4.0 {
        return None;
    }

    // Rotate so the column with the most-negative wrapped longitude (closest to
    // -180 from above) leads, which makes the wrapped axis monotonic.
    let (roll, _) =
        lons.iter()
            .enumerate()
            .fold((0usize, f64::INFINITY), |(roll, min), (i, &lon)| {
                let wrapped = wrap_longitude(lon);
                if wrapped < min {
                    (i, wrapped)
                } else {
                    (roll, min)
                }
            });
    Some(roll)
}

/// Wrap and rotate a `[0, 360)` longitude coordinate axis to a monotonic
/// `[-180, 180)` range, returning it unchanged for axes that aren't eligible
/// near-global ascending grids (see [`wrap_roll`]). The matching data buffer
/// must be rolled with [`LatLngProjection::adjust_data_longitude`] so the
/// coordinate and the data stay aligned.
pub fn adjust_longitude_values(longitudes: Vec<f64>) -> Vec<f64> {
    match wrap_roll(&longitudes) {
        Some(roll) => {
            let wrapped: Vec<f64> = longitudes.iter().map(|&lon| wrap_longitude(lon)).collect();
            rotate_left(&wrapped, roll)
        }
        None => longitudes,
    }
}

/// Reverse a regular 1-D latitude axis so it runs north-to-south (descending),
/// returning it unchanged if it is already descending or too short to tell.
/// The realized-values form of the projector's step-sign test
/// (`needs_north_up_flip`); the two must agree. Row-reverse the matching data
/// with [`LatLngProjection::adjust_data_north_up`] so the coordinate and the
/// data stay aligned. Operates on a 1-D axis only; a flattened 2-D latitude
/// field would have its columns mirrored too.
pub fn adjust_latitude_values(latitudes: Vec<f64>) -> Vec<f64> {
    if latitudes.len() >= 2 && latitudes[1] > latitudes[0] {
        let mut v = latitudes;
        v.reverse();
        v
    } else {
        latitudes
    }
}

/// Rotate a slice left by `roll` positions: `out[i] = values[(i + roll) % n]`.
fn rotate_left(values: &[f64], roll: usize) -> Vec<f64> {
    let n = values.len();
    if n == 0 || roll.is_multiple_of(n) {
        return values.to_vec();
    }
    let roll = roll % n;
    (0..n).map(|i| values[(i + roll) % n]).collect()
}

/// Rotate each row of a row-major `ny × nx` buffer left by `roll` columns. Used
/// to apply a longitude wrap to decoded data so it stays aligned with the
/// wrapped longitude coordinates. Rotates in place, so it needs no second
/// buffer. Leaves the buffer unchanged if `roll` is a no-op or the dimensions
/// don't match its length.
fn rotate_rows_left(data: &mut [f64], ny: usize, nx: usize, roll: usize) {
    if nx == 0 || roll.is_multiple_of(nx) || ny.checked_mul(nx) != Some(data.len()) {
        return;
    }
    let roll = roll % nx;
    for row in data.chunks_exact_mut(nx) {
        row.rotate_left(roll);
    }
}

/// Reverse the row order of a row-major `ny × nx` buffer in place, leaving the
/// columns within each row untouched. Leaves the buffer unchanged if the
/// dimensions don't match its length.
fn reverse_rows(data: &mut [f64], ny: usize, nx: usize) {
    if nx == 0 || ny.checked_mul(nx) != Some(data.len()) {
        return;
    }
    for r in 0..ny / 2 {
        let (top, bottom) = data.split_at_mut((ny - 1 - r) * nx);
        top[r * nx..(r + 1) * nx].swap_with_slice(&mut bottom[..nx]);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    #[test]
    fn test_regular_grid_iterator() {
        let iter = super::RegularCoordinateIterator::new(0.0, 1.0, 10);
        let coords = iter.collect::<Vec<_>>();
        assert_eq!(coords.len(), 10);
        assert!((coords[0] - 0.0).abs() < f64::EPSILON);
        assert!((coords[9] - 9.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_regular_grid_latlng_projection() {
        let latitudes = super::RegularCoordinateIterator::new(0.0, 1.0, 10);
        let longitudes = super::RegularCoordinateIterator::new(0.0, 2.0, 5);
        let projection = super::LatLngProjection::PlateCaree(
            crate::utils::iter::projection::PlateCareeProjection {
                latitudes,
                longitudes,
                projection_name: "latlon".into(),
                projection_params: HashMap::from([("a".into(), 6367470.), ("b".into(), 6367470.)]),
            },
        );
        let (lats, lngs) = projection.lat_lng();
        assert_eq!(lats.len(), 10);
        assert_eq!(lngs.len(), 5);
    }

    #[test]
    fn test_start_end_regular_grid() {
        let start = 0.0;
        let step = 0.25;
        let end = 359.75;
        let count = 1440;

        let iter = super::RegularCoordinateIterator::new(start, step, count);
        assert!((iter.end - end).abs() < f64::EPSILON);
    }

    #[test]
    fn test_wrapped_longitude_grid() {
        // Test ECMWF-style grid that starts at 180° and wraps around the globe
        // Grid: 180°, 180.25°, ..., 359.75°, 0°, 0.25°, ..., 179.75°
        let latitudes = super::RegularCoordinateIterator::new(90.0, -0.25, 721);
        let longitudes = super::RegularCoordinateIterator::new(180.0, 0.25, 1440);
        let projection = super::LatLngProjection::PlateCaree(
            crate::utils::iter::projection::PlateCareeProjection {
                latitudes,
                longitudes,
                projection_name: "latlon".into(),
                projection_params: HashMap::from([("a".into(), 6367470.), ("b".into(), 6367470.)]),
            },
        );

        let (lats, lngs) = projection.lat_lng();

        // Check latitudes are correct
        assert_eq!(lats.len(), 721);
        assert!((lats[0] - 90.0).abs() < f64::EPSILON);
        assert!((lats[720] - (-90.0)).abs() < f64::EPSILON);

        // Check longitudes are normalized
        assert_eq!(lngs.len(), 1440);
        assert!((lngs[0] - 180.0).abs() < f64::EPSILON); // Starts at 180
        assert!((lngs[720] - 0.0).abs() < f64::EPSILON); // Wraps to 0 at index 720
        assert!((lngs[1439] - 179.75).abs() < f64::EPSILON); // Ends at 179.75

        // All longitudes should be in [0, 360) range
        for lng in &lngs {
            assert!(
                *lng >= 0.0 && *lng < 360.0,
                "Longitude {} out of range",
                lng
            );
        }
    }

    fn platecaree(lon_start: f64, lon_step: f64, lon_count: usize) -> super::LatLngProjection {
        platecaree_grid(90.0, -1.0, 5, lon_start, lon_step, lon_count)
    }

    /// Like [`platecaree`], but with a fully configurable latitude axis so tests
    /// can build south-first (ascending) grids to exercise the north-up flip.
    fn platecaree_grid(
        lat_start: f64,
        lat_step: f64,
        lat_count: usize,
        lon_start: f64,
        lon_step: f64,
        lon_count: usize,
    ) -> super::LatLngProjection {
        let latitudes = super::RegularCoordinateIterator::new(lat_start, lat_step, lat_count);
        let longitudes = super::RegularCoordinateIterator::new(lon_start, lon_step, lon_count);
        super::LatLngProjection::PlateCaree(crate::utils::iter::projection::PlateCareeProjection {
            latitudes,
            longitudes,
            projection_name: "latlon".into(),
            projection_params: HashMap::new(),
        })
    }

    #[test]
    fn test_longitude_wrap_roll() {
        // GFS 0.25°: 1440 columns, split at 180° -> column 720.
        assert_eq!(platecaree(0.0, 0.25, 1440).longitude_wrap_roll(), Some(720));
        // GEFS 0.5°: 720 columns -> column 360.
        assert_eq!(platecaree(0.0, 0.5, 720).longitude_wrap_roll(), Some(360));
        // ERA5-style 3° GRIB: 120 columns, 180° at column 60.
        assert_eq!(platecaree(0.0, 3.0, 120).longitude_wrap_roll(), Some(60));
        // ECMWF grid that already starts at 180°: relabel only, no data move.
        assert_eq!(platecaree(180.0, 0.25, 1440).longitude_wrap_roll(), Some(0));
        // Grid already in [-180, 180): nothing to roll.
        assert_eq!(
            platecaree(-180.0, 0.25, 1440).longitude_wrap_roll(),
            Some(0)
        );
    }

    #[test]
    fn test_longitude_wrap_roll_ineligible() {
        // Regional subset (90° wide) is not global -> None.
        assert_eq!(platecaree(0.0, 0.25, 360).longitude_wrap_roll(), None);
        // Descending longitude axis is out of scope -> None.
        assert_eq!(platecaree(359.75, -0.25, 1440).longitude_wrap_roll(), None);
        // Overlapping wrap-around (carries both 0° and 360°) -> None.
        assert_eq!(platecaree(0.0, 0.25, 1441).longitude_wrap_roll(), None);
    }

    #[test]
    fn test_lat_lng_adjusted_monotonic() {
        let projection = platecaree(0.0, 0.5, 720);
        let (_, native) = projection.lat_lng();
        let (lats, lngs) = projection.lat_lng_adjusted(true, false);

        // Latitudes are untouched.
        assert_eq!(lats, projection.lat_lng().0);

        // Strictly monotonic increasing over [-180, 180).
        assert_eq!(lngs.len(), 720);
        assert!((lngs[0] - (-180.0)).abs() < f64::EPSILON);
        assert!((lngs[719] - 179.5).abs() < f64::EPSILON);
        for w in lngs.windows(2) {
            assert!(w[1] > w[0], "not monotonic at {} -> {}", w[0], w[1]);
        }
        for &lng in &lngs {
            assert!((-180.0..180.0).contains(&lng), "out of range: {lng}");
        }

        // No data lost: the wrapped set matches wrapping each native value.
        let mut from_native: Vec<f64> = native.iter().map(|&l| super::wrap_longitude(l)).collect();
        let mut adjusted = lngs.clone();
        from_native.sort_by(|a, b| a.partial_cmp(b).unwrap());
        adjusted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(from_native, adjusted);
    }

    #[test]
    fn test_longitude_wrap_off_column_split() {
        // Cell-centered 1° grid (0.5, 1.5, ... 359.5): 180° falls *between*
        // columns, so the split must land on the most-negative wrapped column
        // (180.5 -> -179.5 at index 180), not on an exact 180° column.
        let projection = platecaree(0.5, 1.0, 360);
        assert_eq!(projection.longitude_wrap_roll(), Some(180));

        let (_, lngs) = projection.lat_lng_adjusted(true, false);
        assert_eq!(lngs.len(), 360);
        assert!((lngs[0] - (-179.5)).abs() < f64::EPSILON);
        assert!((lngs[359] - 179.5).abs() < f64::EPSILON);
        for w in lngs.windows(2) {
            assert!(w[1] > w[0], "not monotonic at {} -> {}", w[0], w[1]);
        }
        for &lng in &lngs {
            assert!((-180.0..180.0).contains(&lng), "out of range: {lng}");
        }

        // Idempotent: wrapping an already-monotonic [-180, 180) axis is a no-op
        // (its roll is 0).
        assert_eq!(super::adjust_longitude_values(lngs.clone()), lngs);
    }

    #[test]
    fn test_lat_lng_adjusted_noop_when_disabled_or_ineligible() {
        let global = platecaree(0.0, 0.5, 720);
        assert_eq!(global.lat_lng_adjusted(false, false), global.lat_lng());

        let regional = platecaree(0.0, 0.25, 360);
        assert_eq!(regional.lat_lng_adjusted(true, false), regional.lat_lng());
    }

    #[test]
    fn test_rotate_rows_left() {
        // 2 rows x 4 cols, roll left by 1.
        let data = vec![0.0, 1.0, 2.0, 3.0, 10.0, 11.0, 12.0, 13.0];
        let rotated = |ny, nx, roll| {
            let mut out = data.clone();
            super::rotate_rows_left(&mut out, ny, nx, roll);
            out
        };
        assert_eq!(
            rotated(2, 4, 1),
            vec![1.0, 2.0, 3.0, 0.0, 11.0, 12.0, 13.0, 10.0]
        );
        // A roll larger than a row wraps around.
        assert_eq!(rotated(2, 4, 5), rotated(2, 4, 1));

        // roll == 0 and roll == nx are no-ops.
        assert_eq!(rotated(2, 4, 0), data);
        assert_eq!(rotated(2, 4, 4), data);

        // Mismatched dimensions leave the buffer unchanged.
        assert_eq!(rotated(3, 4, 1), data);
    }

    #[test]
    fn test_needs_north_up_flip() {
        // South-first (ascending) latitude axis: row 0 is the southern-most, so a
        // flip is needed to put north first.
        assert!(platecaree_grid(-90.0, 1.0, 5, 0.0, 1.0, 4).needs_north_up_flip());
        // North-first (descending) latitude axis: already north-first, no flip.
        assert!(!platecaree_grid(90.0, -1.0, 5, 0.0, 1.0, 4).needs_north_up_flip());
    }

    #[test]
    fn test_reverse_rows() {
        // 3 rows x 2 cols: reverse the row order, columns within each row intact.
        let mut data = vec![0.0, 1.0, 10.0, 11.0, 20.0, 21.0];
        super::reverse_rows(&mut data, 3, 2);
        assert_eq!(data, vec![20.0, 21.0, 10.0, 11.0, 0.0, 1.0]);

        // Even row count reverses cleanly too (2 rows x 3 cols).
        let mut even = vec![0.0, 1.0, 2.0, 10.0, 11.0, 12.0];
        super::reverse_rows(&mut even, 2, 3);
        assert_eq!(even, vec![10.0, 11.0, 12.0, 0.0, 1.0, 2.0]);

        // Mismatched dimensions leave the buffer unchanged.
        let mut mismatched = vec![0.0, 1.0, 10.0, 11.0, 20.0, 21.0];
        super::reverse_rows(&mut mismatched, 4, 2);
        assert_eq!(mismatched, vec![0.0, 1.0, 10.0, 11.0, 20.0, 21.0]);
        // Zero-width buffer leaves the buffer unchanged.
        super::reverse_rows(&mut mismatched, 0, 0);
        assert_eq!(mismatched, vec![0.0, 1.0, 10.0, 11.0, 20.0, 21.0]);
    }

    #[test]
    fn test_adjust_data_north_up() {
        // 3 rows x 2 cols of data aligned with the latitude axis row-for-row.
        let data = vec![0.0, 1.0, 10.0, 11.0, 20.0, 21.0];

        // South-first grid: rows are reversed so the northern-most row leads.
        let south_first = platecaree_grid(-90.0, 1.0, 3, 0.0, 1.0, 2);
        assert_eq!(
            south_first.adjust_data_north_up(data.clone(), true),
            vec![20.0, 21.0, 10.0, 11.0, 0.0, 1.0]
        );
        // ...but only when north_up is requested.
        assert_eq!(south_first.adjust_data_north_up(data.clone(), false), data);

        // North-first grid: already north-first, so it is a no-op even when set.
        let north_first = platecaree_grid(90.0, -1.0, 3, 0.0, 1.0, 2);
        assert_eq!(north_first.adjust_data_north_up(data.clone(), true), data);
    }

    #[test]
    fn test_lat_lng_adjusted_north_up() {
        // South-first axis: lat_lng_adjusted(_, true) reverses the latitude axis
        // so it runs north-to-south (descending); longitudes are untouched.
        let south_first = platecaree_grid(-90.0, 1.0, 5, 0.0, 1.0, 4);
        let (lats, lngs) = south_first.lat_lng_adjusted(false, true);
        for w in lats.windows(2) {
            assert!(
                w[1] < w[0],
                "latitudes should descend: {} -> {}",
                w[0],
                w[1]
            );
        }
        assert!((lats[0] - (-86.0)).abs() < f64::EPSILON);
        assert!((lats[4] - (-90.0)).abs() < f64::EPSILON);
        assert_eq!(lngs, south_first.lat_lng().1);

        // North-first axis: already north-first, so north_up leaves it unchanged.
        let north_first = platecaree_grid(90.0, -1.0, 5, 0.0, 1.0, 4);
        assert_eq!(
            north_first.lat_lng_adjusted(false, true),
            north_first.lat_lng()
        );
    }

    #[test]
    fn test_adjust_latitude_values() {
        // Ascending (south-first) axis is reversed to descending (north-first).
        assert_eq!(
            super::adjust_latitude_values(vec![-90.0, -45.0, 0.0, 45.0, 90.0]),
            vec![90.0, 45.0, 0.0, -45.0, -90.0]
        );
        // Already-descending axis is left unchanged.
        let descending = vec![90.0, 45.0, 0.0, -45.0, -90.0];
        assert_eq!(
            super::adjust_latitude_values(descending.clone()),
            descending
        );
        // Idempotent: reversing an already-descending axis is a no-op.
        let once = super::adjust_latitude_values(vec![-90.0, 0.0, 90.0]);
        assert_eq!(super::adjust_latitude_values(once.clone()), once);
        // Too short to tell: returned unchanged.
        assert_eq!(super::adjust_latitude_values(vec![5.0]), vec![5.0]);
    }

    /// A projected grid built on any projection must flow through the shared
    /// `Projected` arm: not a regular lat/lng grid, dimensions read off the x
    /// and y iterators, and lat/lng inverse-projected per point.
    #[test]
    fn projected_grid_is_projection_agnostic() {
        use super::{GridProjection, ProjectedGrid};
        use crate::utils::projections::mercator::Mercator;
        use mappers::Ellipsoid;

        fn ncep_sphere() -> Ellipsoid {
            Ellipsoid {
                A: 6_371_229.0,
                B: 6_371_229.0,
                E: 0.0,
                F: 0.0,
            }
        }

        let projection = Mercator::new(0.0, 20.0, ncep_sphere());
        let grid = super::LatLngProjection::Projected(ProjectedGrid {
            x: super::RegularCoordinateIterator::new(-17_971_571.0, 2500.0, 3),
            y: super::RegularCoordinateIterator::new(1_925_130.0, 2500.0, 2),
            projection: GridProjection::Mercator(projection),
            projection_name: "merc".to_string(),
            projection_params: HashMap::new(),
        });

        assert!(!grid.is_regular_latlng_grid());
        assert_eq!(grid.x().len(), 3);
        assert_eq!(grid.y().len(), 2);

        let (lats, lngs) = grid.lat_lng();
        assert_eq!(lats.len(), 6, "one value per grid point, row-major");
        assert_eq!(lngs.len(), 6);
        // Mercator rows share a latitude and columns share a longitude.
        assert!((lats[0] - lats[1]).abs() < 1e-9);
        assert!((lngs[0] - lngs[3]).abs() < 1e-9);
        assert!(lats[3] > lats[0], "y ascends northward");
    }

    #[test]
    fn test_north_up_and_longitude_wrap_composable() {
        // Synthetic south-first global grid: ascending latitudes (flip needed) and
        // an ascending [0, 360) longitude axis (wrap/roll needed). The two
        // adjustments are orthogonal: north_up permutes rows, the wrap rolls
        // columns, and both can be applied together.
        let ny = 4usize;
        let nx = 4usize; // 0, 90, 180, 270 -> rolls by 2 to lead with -180.
        let projection = platecaree_grid(-90.0, 60.0, ny, 0.0, 90.0, nx);

        // Coordinates: latitudes reversed (descending) and longitudes wrapped.
        let (lats, lngs) = projection.lat_lng_adjusted(true, true);
        for w in lats.windows(2) {
            assert!(w[1] < w[0], "latitudes should descend");
        }
        assert!((lngs[0] - (-180.0)).abs() < f64::EPSILON);
        for w in lngs.windows(2) {
            assert!(w[1] > w[0], "longitudes should ascend monotonically");
        }

        // Data: build a buffer whose value encodes (row, col) so we can verify
        // both the row reversal and the column roll happened together.
        let data: Vec<f64> = (0..ny)
            .flat_map(|r| (0..nx).map(move |c| (r * 10 + c) as f64))
            .collect();
        let rolled = projection.adjust_data_longitude(data.clone(), true);
        let both = projection.adjust_data_north_up(rolled, true);
        // Expected: rows reversed, then within each row columns rolled left by 2.
        let mut expected = Vec::with_capacity(data.len());
        for r in (0..ny).rev() {
            for c in 0..nx {
                expected.push((r * 10 + (c + 2) % nx) as f64);
            }
        }
        assert_eq!(both, expected);
    }

    /// An HRRR-like Lambert conformal grid whose first row cannot be inverse
    /// projected. `y` starts at 0 with an infinite step, so its rows are
    /// `0 + inf * 0 = NaN` (mappers rejects it with `InverseProjectionImpossible`)
    /// and `inf` (which inverts to the south pole).
    fn lambert_grid_with_unprojectable_row() -> super::LatLngProjection {
        use super::{GridProjection, ProjectedGrid, RegularCoordinateIterator};
        use crate::utils::projections::lambert_conformal::LambertConformal;
        use mappers::Ellipsoid;

        let lcc = LambertConformal::new(-97.5, 38.5, 38.5, 38.5, Ellipsoid::WGS84).unwrap();
        super::LatLngProjection::Projected(ProjectedGrid {
            x: RegularCoordinateIterator::new(-1_000_000.0, 3_000.0, 3),
            y: RegularCoordinateIterator::new(0.0, f64::INFINITY, 2),
            projection: GridProjection::LambertConformalConic(lcc),
            projection_name: "lambert_conformal_conic".into(),
            projection_params: HashMap::new(),
        })
    }

    #[test]
    fn test_failed_inverse_projection_is_nan_not_panic() {
        let projection = lambert_grid_with_unprojectable_row();
        let super::LatLngProjection::Projected(grid) = &projection else {
            unreachable!()
        };
        assert!(
            grid.projection
                .inverse_project(-1_000_000.0, f64::NAN)
                .is_err(),
            "fixture should contain a point the projection cannot invert"
        );

        let (lats, lngs) = projection.lat_lng();

        // The arrays keep the full grid shape: 2 rows x 3 columns.
        assert_eq!(lats.len(), 6);
        assert_eq!(lngs.len(), 6);
        // The unprojectable row is NaN...
        assert!(lats[..3].iter().all(|v| v.is_nan()));
        assert!(lngs[..3].iter().all(|v| v.is_nan()));
        // ...and the row that does project is unaffected.
        assert!(lats[3..].iter().all(|v| v.is_finite()));
        assert!(lngs[3..].iter().all(|v| v.is_finite()));

        // Everything built on lat_lng() survives the NaNs too.
        let (lats, lngs) = projection.lat_lng_adjusted(true, true);
        assert_eq!((lats.len(), lngs.len()), (6, 6));
        let (min_lng, min_lat, max_lng, max_lat) = projection.bbox();
        assert!([min_lng, min_lat, max_lng, max_lat]
            .iter()
            .all(|v| v.is_finite()));

        let (a, b) = projection.project_xy(f64::NAN, 0.0);
        assert!(a.is_nan() && b.is_nan());
        let (a, b) = projection.project_latlng(0.0, f64::NAN);
        assert!(a.is_nan() && b.is_nan());
    }

    /// An HRRR-like Lambert conformal grid that projects cleanly everywhere.
    fn lambert_grid() -> super::LatLngProjection {
        use super::{GridProjection, ProjectedGrid, RegularCoordinateIterator};
        use crate::utils::projections::lambert_conformal::LambertConformal;
        use mappers::{Ellipsoid, Projection};

        let lcc = LambertConformal::new(-97.5, 38.5, 38.5, 38.5, Ellipsoid::WGS84).unwrap();
        // HRRR's first grid point.
        let (x0, y0) = lcc.project(-122.719528, 21.138123).unwrap();
        super::LatLngProjection::Projected(ProjectedGrid {
            x: RegularCoordinateIterator::new(x0, 3_000.0, 4),
            y: RegularCoordinateIterator::new(y0, 3_000.0, 3),
            projection: GridProjection::LambertConformalConic(lcc),
            projection_name: "lambert_conformal_conic".into(),
            projection_params: HashMap::new(),
        })
    }

    fn assert_close(actual: (f64, f64), expected: (f64, f64), tol: f64) {
        assert!(
            (actual.0 - expected.0).abs() < tol && (actual.1 - expected.1).abs() < tol,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn test_projected_point_conversions() {
        let projection = lambert_grid();
        let (lats, lngs) = projection.lat_lng();
        let xs = projection.x();
        let ys = projection.y();

        // latlng_start/end are the first and last grid points as (lat, lng).
        assert_close(projection.latlng_start(), (lats[0], lngs[0]), 1e-9);
        assert_close(
            projection.latlng_end(),
            (lats[lats.len() - 1], lngs[lngs.len() - 1]),
            1e-9,
        );
        assert_close(projection.latlng_start(), (21.138123, -122.719528), 1e-6);

        // project_xy: (x, y) -> (lat, lng); project_latlng: (lat, lng) -> (x, y),
        // round-tripping to within a millimetre.
        let (lat, lng) = projection.project_xy(xs[1], ys[2]);
        assert_close((lat, lng), (lats[2 * 4 + 1], lngs[2 * 4 + 1]), 1e-9);
        assert_close(projection.project_latlng(lat, lng), (xs[1], ys[2]), 1e-3);
    }

    #[test]
    fn test_plate_caree_point_conversions() {
        let projection = platecaree_grid(10.0, -1.0, 3, 100.0, 2.0, 4);

        assert_eq!(projection.latlng_start(), (10.0, 100.0));
        assert_eq!(projection.latlng_end(), (8.0, 106.0));
        assert_eq!(projection.project_xy(102.0, 9.0), (9.0, 102.0));
        assert_eq!(projection.project_latlng(9.0, 102.0), (102.0, 9.0));
    }
}
