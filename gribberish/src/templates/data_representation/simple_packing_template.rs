use crate::sections::data_representation::DataRepresentationSection;
use bitvec::prelude::*;

use super::data_representation_template::DataRepresentationTemplate;
use super::tables::OriginalFieldValue;
use crate::error::GribberishError;
use crate::utils::read_f32_from_bytes;
use crate::{
    templates::template::{Template, TemplateType},
    utils::{
        alloc::{try_filled, try_zeroed},
        bits::{bits_to_bytes, unpack_fixed, MAX_WIDTH},
        read_u16_from_bytes,
        scaling::Scaling,
    },
};

pub struct SimplePackingDataRepresentationTemplate {
    data: Vec<u8>,
}

impl Template for SimplePackingDataRepresentationTemplate {
    fn data(&self) -> &[u8] {
        self.data.as_slice()
    }

    fn template_number(&self) -> u16 {
        0
    }

    fn template_type(&self) -> TemplateType {
        TemplateType::DataRepresentation
    }

    fn template_name(&self) -> &str {
        "grid point data - simple packing"
    }
}

impl SimplePackingDataRepresentationTemplate {
    pub fn new(data: Vec<u8>) -> SimplePackingDataRepresentationTemplate {
        SimplePackingDataRepresentationTemplate { data }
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
}

impl DataRepresentationTemplate<f64> for SimplePackingDataRepresentationTemplate {
    fn compression_type(&self) -> String {
        "Simple Grid Packing".into()
    }

    fn bit_count_per_datapoint(&self) -> usize {
        self.bit_count() as usize
    }

    fn unpack(&self, bits: &BitSlice<u8, Msb0>) -> Result<Vec<f64>, GribberishError> {
        self.unpack_bytes(&bits_to_bytes(bits), 0)
    }

    fn unpack_bytes(&self, data: &[u8], grid_points: usize) -> Result<Vec<f64>, GribberishError> {
        let count = DataRepresentationSection::from_data(&self.data).data_point_count();
        let width: usize = self.bit_count().into();
        if width == 0 {
            // A zero bit width is a constant field: every value is the reference value,
            // without scaling. We match the NCEP g2c and ecCodes simple-packing decoders,
            // and the zero-group convention in the complex packing templates.
            return try_filled(self.reference_value() as f64, count, grid_points);
        }
        if width > MAX_WIDTH {
            return Err(GribberishError::DataRepresentationTemplateError(format!(
                "Unsupported simple packing width of {width} bits"
            )));
        }

        // A short payload yields the values it holds; the caller compares that with
        // the grid.
        let count = count.min(data.len().saturating_mul(8) / width);
        let scaling = Scaling::new(
            self.binary_scale_factor(),
            self.decimal_scale_factor(),
            self.reference_value(),
        );
        let mut values = try_zeroed(count, grid_points)?;
        unpack_fixed(data, width, &mut values, |raw| scaling.apply(raw as f64));
        Ok(values)
    }
}
