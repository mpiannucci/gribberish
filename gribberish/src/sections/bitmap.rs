use super::grib_section::GribSection;
use crate::utils::bitmap::{count_present, expand};
use crate::utils::{read_u32_from_bytes, read_u8_from_bytes};

pub struct BitmapSection<'a> {
    data: &'a [u8],
}

impl<'a> BitmapSection<'a> {
    pub fn from_data(data: &'a [u8]) -> Self {
        BitmapSection { data }
    }

    pub fn has_bitmap(&self) -> bool {
        self.data.get(5) == Some(&0)
    }

    pub fn raw_bitmap_data(&self) -> &[u8] {
        self.data.get(6..).unwrap_or_default()
    }

    /// Spread packed values over the points the bitmap marks as present, with NaN for the
    /// rest. If there are too few values for the bitmap, every point is NaN.
    pub fn map_data(&self, unmapped_data: Vec<f64>) -> Vec<f64> {
        let bitmap = self.raw_bitmap_data();
        self.map_points(unmapped_data, bitmap.len() * 8)
    }

    /// [`map_data`](Self::map_data) for a grid of `points` points, ignoring any padding at
    /// the end of the bitmap, which must be long enough.
    pub(crate) fn map_points(&self, mut values: Vec<f64>, points: usize) -> Vec<f64> {
        let bitmap = self.raw_bitmap_data();
        let present = count_present(bitmap, points);
        if values.len() < present {
            values.clear();
            values.resize(points, f64::NAN);
            return values;
        }
        expand(&mut values, bitmap, points, present);
        values
    }

    pub fn data_index(&self, index: usize) -> Option<usize> {
        if !self.has_bitmap() {
            return Some(index);
        }

        let bitmap = self.raw_bitmap_data();
        let byte = bitmap.get(index / 8)?;
        if byte & (0x80 >> (index % 8)) == 0 {
            return None;
        }
        // The packed values hold one entry for each set bit before this one.
        Some(count_present(bitmap, index))
    }
}

impl<'a> GribSection for BitmapSection<'a> {
    fn len(&self) -> usize {
        read_u32_from_bytes(self.data, 0).unwrap_or(0) as usize
    }

    fn number(&self) -> u8 {
        read_u8_from_bytes(self.data, 4).unwrap_or(0)
    }
}
