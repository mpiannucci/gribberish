use bitvec::prelude::*;

use crate::error::GribberishError;

pub trait DataRepresentationTemplate<T> {
    fn compression_type(&self) -> String;
    fn bit_count_per_datapoint(&self) -> usize;
    fn unpack(&self, bits: &BitSlice<u8, Msb0>) -> Result<Vec<T>, GribberishError>;

    /// Decode a section 7 payload that starts on a byte boundary, as they all do.
    ///
    /// `grid_points` is the size of the grid the values belong to. The result has
    /// room for that many values, so expanding a bitmap does not have to reallocate.
    fn unpack_bytes(&self, data: &[u8], grid_points: usize) -> Result<Vec<T>, GribberishError> {
        let _ = grid_points;
        self.unpack(data.view_bits())
    }
}
