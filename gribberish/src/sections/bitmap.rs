use bitvec::prelude::*;

use super::grib_section::GribSection;
use crate::utils::read_u32_from_bytes;
use std::iter::Iterator;
use std::vec::Vec;

pub struct BitmapSection<'a> {
    data: &'a [u8],
}

impl<'a> BitmapSection<'a> {
    pub fn from_data(data: &'a [u8]) -> Self {
        BitmapSection { data }
    }

    pub fn has_bitmap(&self) -> bool {
        self.data[5] == 0
    }

    pub fn raw_bitmap_data(&self) -> &[u8] {
        &self.data[6..]
    }

    pub fn map_data(&self, unmapped_data: Vec<f64>) -> Vec<f64> {
        let bitmask = self.raw_bitmap_data().view_bits::<Msb0>();
        let defined = bitmask.count_ones();
        if unmapped_data.len() < defined {
            return vec![f64::NAN; bitmask.len()];
        }

        // Spread the packed values out in place, back to front. Point `i` takes
        // packed value `src`, the number of set bits before it, so `src <= i`
        // and that slot has not been overwritten yet.
        let mut data = unmapped_data;
        // Grow to exactly the grid size: plain `resize` would round capacity up
        // to double the packed length.
        data.reserve_exact(bitmask.len().saturating_sub(data.len()));
        data.resize(bitmask.len(), 0.0);
        let mut src = defined;
        for (i, mask) in bitmask.iter().enumerate().rev() {
            data[i] = if *mask {
                src -= 1;
                data[src]
            } else {
                f64::NAN
            };
        }

        data
    }

    pub fn data_index(&self, index: usize) -> Option<usize> {
        if !self.has_bitmap() {
            return Some(index);
        }

        // 110101011 01101101
        // 012345678
        // 5 - 2 = 3
        let bitmask = self.raw_bitmap_data().view_bits::<Msb0>();
        if bitmask.len() <= index || !bitmask[index] {
            return None;
        }

        let mut nan_count: usize = 0;
        for i in (0..index).rev() {
            if !bitmask[i] {
                nan_count += 1;
            }
        }

        Some(index - nan_count)

        // EXPERIMENTAL
        // let raw_bitmap = self.raw_bitmap_data();
        // let mut index_counter: usize = 0;

        // for i in 0..raw_bitmap.len() {
        //     let valid_count = positive_bit_count(&raw_bitmap[i]);
        //     if index > i * 8 {
        //         // println!("{}: {}", index_counter, valid_count);
        //         index_counter += valid_count as usize;
        //         continue;
        //     }

        //     let bits = byte_to_bits(&raw_bitmap[i]);
        //     let stop_index = (i*8) - index;
        //     index_counter += raw_bitmap[0..stop_index].iter().sum::<u8>() as usize;
        //     break;
        // }

        // Some(index_counter.into())
    }
}

impl<'a> GribSection for BitmapSection<'a> {
    fn len(&self) -> usize {
        read_u32_from_bytes(&self.data[0..4], 0).unwrap_or(0) as usize
    }

    fn number(&self) -> u8 {
        self.data[4]
    }
}
