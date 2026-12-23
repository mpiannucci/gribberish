use bitvec::prelude::*;

use super::{tables::OriginalFieldValue, DataRepresentationTemplate};
use crate::{
    error::GribberishError,
    sections::data_representation::DataRepresentationSection,
    templates::template::{Template, TemplateType},
    utils::{
        alloc::try_zeroed, bits::bits_to_bytes, read_f32_from_bytes, read_u16_from_bytes,
        scaling::Scaling,
    },
};
use png::{Decoder, Transformations};

pub struct PNGDataRepresentationTemplate {
    data: Vec<u8>,
}

impl Template for PNGDataRepresentationTemplate {
    fn data(&self) -> &[u8] {
        self.data.as_slice()
    }

    fn template_number(&self) -> u16 {
        40
    }

    fn template_type(&self) -> TemplateType {
        TemplateType::DataRepresentation
    }

    fn template_name(&self) -> &str {
        "grid point data - PNG compression"
    }
}

impl PNGDataRepresentationTemplate {
    pub fn new(data: Vec<u8>) -> PNGDataRepresentationTemplate {
        PNGDataRepresentationTemplate { data }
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

impl DataRepresentationTemplate<f64> for PNGDataRepresentationTemplate {
    fn compression_type(&self) -> String {
        "PNG".into()
    }

    fn bit_count_per_datapoint(&self) -> usize {
        self.bit_count() as usize
    }

    fn unpack(&self, bits: &BitSlice<u8, Msb0>) -> Result<Vec<f64>, GribberishError> {
        self.unpack_bytes(&bits_to_bytes(bits), 0)
    }

    fn unpack_bytes(&self, data: &[u8], grid_points: usize) -> Result<Vec<f64>, GribberishError> {
        let error = |message: String| {
            GribberishError::DataRepresentationTemplateError(format!(
                "PNG decode failed: {message}"
            ))
        };
        let png_error = |e: png::DecodingError| error(e.to_string());

        // GRIB2 template 5.41 packs each point as one big-endian integer spread across the
        // image's samples: 1-8 bits as greyscale, 16 bits as 16-bit greyscale, 24 bits as
        // RGB and 32 bits as RGBA. Expand sub-byte depths so every sample is a whole byte,
        // then size each point from the decoded image rather than assuming two bytes.
        let mut decoder = Decoder::new(data);
        decoder.set_transformations(Transformations::EXPAND);
        let mut reader = decoder.read_info().map_err(png_error)?;

        // A few kilobytes of PNG can describe a huge image, so check it against the
        // number of points before decoding.
        let expected = DataRepresentationSection::from_data(&self.data)
            .data_point_count()
            .max(grid_points);
        let (width, height) = reader.info().size();
        let points = (width as usize).saturating_mul(height as usize);
        if points > expected {
            return Err(error(format!(
                "{width}x{height} image for a field of {expected} points"
            )));
        }

        let scaling = Scaling::new(
            self.binary_scale_factor(),
            self.decimal_scale_factor(),
            self.reference_value(),
        );
        let (color_type, bit_depth) = reader.output_color_type();
        let bytes_per_datapoint = (bit_depth as usize).max(8) / 8 * color_type.samples();
        let mut values = try_zeroed(points, grid_points)?;

        if reader.info().interlaced {
            // Rows arrive out of order, so the whole image has to be assembled first.
            let mut image_data: Vec<u8> = vec![0; reader.output_buffer_size()];
            reader.next_frame(&mut image_data).map_err(png_error)?;
            scale_row(&image_data, bytes_per_datapoint, scaling, &mut values);
        } else {
            for values in values.chunks_mut((width as usize).max(1)) {
                let row = reader
                    .next_row()
                    .map_err(png_error)?
                    .ok_or_else(|| error("missing rows".into()))?;
                scale_row(row.data(), bytes_per_datapoint, scaling, values);
            }
        }

        Ok(values)
    }
}

/// Convert big-endian samples of `bytes_per_datapoint` bytes to scaled values.
fn scale_row(samples: &[u8], bytes_per_datapoint: usize, scaling: Scaling, values: &mut [f64]) {
    match bytes_per_datapoint {
        1 => {
            for (value, &sample) in values.iter_mut().zip(samples) {
                *value = scaling.apply(sample as f64);
            }
        }
        2 => {
            for (value, &sample) in values.iter_mut().zip(samples.as_chunks::<2>().0) {
                *value = scaling.apply(u16::from_be_bytes(sample) as f64);
            }
        }
        _ => {
            for (value, point) in values
                .iter_mut()
                .zip(samples.chunks_exact(bytes_per_datapoint))
            {
                let packed = point.iter().fold(0u32, |acc, &b| (acc << 8) | b as u32);
                *value = scaling.apply(packed as f64);
            }
        }
    }
}
