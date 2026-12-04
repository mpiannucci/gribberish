use crate::sections::data_representation::DataRepresentationSection;
use bitvec::prelude::*;

use std::iter;

use itertools::izip;

use crate::{
    error::GribberishError,
    templates::template::{Template, TemplateType},
    utils::{read_f32_from_bytes, read_u16_from_bytes, read_u32_from_bytes},
};

use super::{
    tables::{
        GroupSplittingMethod, MissingValueManagement, OriginalFieldValue, SpatialDifferencingOrder,
    },
    DataRepresentationTemplate,
};

pub struct ComplexSpatialPackingDataRepresentationTemplate {
    data: Vec<u8>,
}

impl Template for ComplexSpatialPackingDataRepresentationTemplate {
    fn data(&self) -> &[u8] {
        self.data.as_slice()
    }

    fn template_number(&self) -> u16 {
        2
    }

    fn template_type(&self) -> TemplateType {
        TemplateType::DataRepresentation
    }

    fn template_name(&self) -> &str {
        "grid point data - complex packing with spatial differencing"
    }
}

impl ComplexSpatialPackingDataRepresentationTemplate {
    pub fn new(data: Vec<u8>) -> ComplexSpatialPackingDataRepresentationTemplate {
        ComplexSpatialPackingDataRepresentationTemplate { data }
    }

    pub fn reference_value(&self) -> f32 {
        read_f32_from_bytes(self.data.as_slice(), 11).unwrap_or(0.0)
    }

    pub fn binary_scale_factor(&self) -> i16 {
        as_signed!(
            read_u16_from_bytes(self.data.as_slice(), 15).unwrap_or(0),
            16,
            i16
        )
    }

    pub fn decimal_scale_factor(&self) -> i16 {
        as_signed!(
            read_u16_from_bytes(self.data.as_slice(), 17).unwrap_or(0),
            16,
            i16
        )
    }

    pub fn bit_count(&self) -> u8 {
        self.data[19]
    }

    pub fn original_field_value(&self) -> OriginalFieldValue {
        self.data[20].into()
    }

    pub fn group_splitting_method(&self) -> GroupSplittingMethod {
        self.data[21].into()
    }

    pub fn missing_value_management(&self) -> MissingValueManagement {
        self.data[22].into()
    }

    pub fn primary_missing_value_substitute(&self) -> f32 {
        read_f32_from_bytes(self.data.as_slice(), 23).unwrap_or(0.0)
    }

    pub fn secondary_missing_value_substitute(&self) -> f32 {
        read_f32_from_bytes(self.data.as_slice(), 27).unwrap_or(0.0)
    }

    pub fn number_of_groups(&self) -> u32 {
        read_u32_from_bytes(self.data.as_slice(), 31).unwrap()
    }

    pub fn group_width_reference(&self) -> u8 {
        self.data[35]
    }

    pub fn group_width_bits(&self) -> u8 {
        self.data[36]
    }

    pub fn group_length_reference(&self) -> u32 {
        read_u32_from_bytes(self.data.as_slice(), 37).unwrap()
    }

    pub fn group_length_increment(&self) -> u8 {
        self.data[41]
    }

    pub fn group_last_length(&self) -> u32 {
        read_u32_from_bytes(self.data.as_slice(), 42).unwrap()
    }

    pub fn group_length_bits(&self) -> u8 {
        self.data[46]
    }

    pub fn spatial_differencing_order(&self) -> SpatialDifferencingOrder {
        self.data[47].into()
    }

    pub fn number_of_octets_for_differencing(&self) -> u8 {
        self.data[48]
    }
}

impl DataRepresentationTemplate<f64> for ComplexSpatialPackingDataRepresentationTemplate {
    fn compression_type(&self) -> String {
        "Complex Grid Packing with Spatial Differencing".into()
    }

    fn bit_count_per_datapoint(&self) -> usize {
        self.bit_count() as usize
    }

    fn unpack(&self, bits: &BitSlice<u8, Msb0>) -> Result<Vec<f64>, GribberishError> {
        let ng = self.number_of_groups() as usize;
        if ng == 0 {
            let count = DataRepresentationSection::from_data(&self.data).data_point_count();
            // Decode zero-group constants as the reference value without scaling.
            // This follows a long-standing NCEP convention arising from a decimal-scaling bug:
            // https://www.cpc.ncep.noaa.gov/products/wesley/wgrib2/g2clib.html
            // We match wgrib2, ecCodes and GDAL default behavior.
            return Ok(vec![self.reference_value() as f64; count]);
        }
        let bits_for_differencing = self.number_of_octets_for_differencing() as usize * 8;
        let mut idx = 0;
        let d1: u32 = bits[idx..idx + bits_for_differencing].load_be();
        let d1: i32 = as_signed!(d1, bits_for_differencing, i32);
        idx += bits_for_differencing;

        let d2: u32 = if self.spatial_differencing_order() == SpatialDifferencingOrder::Second {
            let val = bits[idx..idx + bits_for_differencing].load_be();
            idx += bits_for_differencing;
            val
        } else {
            0
        };
        let d2: i32 = as_signed!(d2, bits_for_differencing, i32);

        let dmin: u32 = bits[idx..idx + bits_for_differencing].load_be();
        let dmin: i32 = as_signed!(dmin, bits_for_differencing, i32);
        idx += bits_for_differencing;

        let group_reference_start = idx;
        let n_reference_bits = self.bit_count() as usize;
        let group_references = (0..ng).map(|ig| {
            if n_reference_bits == 0 {
                0
            } else {
                let start = group_reference_start + ig * n_reference_bits;
                bits[start..start + n_reference_bits].load_be::<u32>()
            }
        });

        let group_widths_start =
            group_reference_start + (((ng * n_reference_bits) as f32 / 8.0).ceil() as usize * 8);
        let n_width_bits = self.group_width_bits() as usize;

        let group_widths = (0..ng).map(|ig| {
            if n_width_bits == 0 {
                self.group_width_reference() as u32
            } else {
                let start = group_widths_start + ig * n_width_bits;
                let value = bits[start..start + n_width_bits].load_be::<u32>();
                value + self.group_width_reference() as u32
            }
        });

        let group_lengths_start =
            group_widths_start + (((ng * n_width_bits) as f32 / 8.0).ceil() as usize * 8);
        let n_length_bits = self.group_length_bits() as usize;
        let group_lengths = (0..ng - 1)
            .map(|ig| {
                if n_length_bits == 0 {
                    self.group_length_reference()
                } else {
                    let start = group_lengths_start + ig * n_length_bits;
                    let value = bits[start..start + n_length_bits].load_be::<u32>();
                    value * self.group_length_increment() as u32 + self.group_length_reference()
                }
            })
            .chain(iter::once(self.group_last_length()));

        let mut pos =
            group_lengths_start + (((ng * n_length_bits) as f32 / 8.0).ceil() as usize * 8);

        // Missing-value handling (GRIB2 92.9.4): when missing-value management is
        // active, the all-ones bit pattern marks a missing value. For a group with
        // width 0 the *reference* carries the pattern (so the whole group is
        // missing); otherwise each packed value is checked. Missing points are
        // emitted as NaN and, crucially, are skipped by the spatial-differencing
        // reconstruction -- the encoder only differenced the defined values, so the
        // running state must not advance across a gap (otherwise the second-order
        // sum diverges into garbage).
        let mvm = self.missing_value_management();
        let ref_all_ones = if n_reference_bits == 0 {
            0
        } else {
            (1u32 << n_reference_bits) - 1
        };
        let is_missing = |width: u32, raw: u32| -> bool {
            match mvm {
                MissingValueManagement::NoMissingValues => false,
                MissingValueManagement::IncludesMissingPrimary => {
                    width != 0 && raw == (1u32 << width) - 1
                }
                MissingValueManagement::IncludesMissingPrimarySecondary => {
                    width != 0 && (raw == (1u32 << width) - 1 || raw == (1u32 << width) - 2)
                }
            }
        };
        let group_missing = |reference: u32| -> bool {
            match mvm {
                MissingValueManagement::NoMissingValues => false,
                MissingValueManagement::IncludesMissingPrimary => reference == ref_all_ones,
                MissingValueManagement::IncludesMissingPrimarySecondary => {
                    reference == ref_all_ones || reference == ref_all_ones.wrapping_sub(1)
                }
            }
        };

        let second_order = self.spatial_differencing_order() == SpatialDifferencingOrder::Second;
        let bscale = 2_f64.powi(self.binary_scale_factor() as i32);
        let dscale = 10_f64.powi(-(self.decimal_scale_factor() as i32));
        let reference_value = self.reference_value() as f64;
        let scale = |x: i32| -> f64 { (x as f64 * bscale + reference_value) * dscale };

        // Size the output from the header to avoid growing it by doubling. A bad
        // count just skips the reservation.
        let count = DataRepresentationSection::from_data(&self.data).data_point_count();
        let mut values: Vec<f64> = Vec::new();
        let _ = values.try_reserve_exact(count);
        // Running reconstruction state over the *defined* value stream.
        let mut prev = 0i32; // most recent reconstructed value
        let mut prev2 = 0i32; // the one before that
        let mut n_defined = 0usize;

        for (reference, width, length) in izip!(group_references, group_widths, group_lengths) {
            let n_bits = (width * length) as usize;
            for i in 0..length {
                let raw = if width == 0 {
                    reference
                } else {
                    bits[pos + (i * width) as usize..pos + (i * width) as usize + width as usize]
                        .load_be::<u32>()
                };

                let missing = if width == 0 {
                    group_missing(reference)
                } else {
                    is_missing(width, raw)
                };

                if missing {
                    values.push(f64::NAN);
                    continue;
                }

                let stored = if width == 0 {
                    reference as i32
                } else {
                    raw as i32 + reference as i32
                };

                let value = if n_defined == 0 {
                    d1
                } else if second_order && n_defined == 1 {
                    d2
                } else if second_order {
                    stored + 2 * prev - prev2 + dmin
                } else {
                    stored + prev + dmin
                };

                prev2 = prev;
                prev = value;
                n_defined += 1;
                values.push(scale(value));
            }
            pos += n_bits;
        }

        Ok(values)
    }
}
