/// GRIB1 Binary Data Section (Section 4)
///
/// The BDS contains the actual packed data values.
/// This implementation handles simple packing (most common).
use crate::utils::alloc::{try_filled, try_zeroed};
use crate::utils::bits::{unpack_fixed, MAX_WIDTH};
use crate::utils::convert::{
    read_grib1_sign_magnitude_i16_from_bytes, read_ibm_f32_from_bytes, read_u24_from_bytes,
};

#[derive(Debug, Clone)]
pub struct Grib1BinaryDataSection {
    data: Vec<u8>,
}

impl Grib1BinaryDataSection {
    pub fn from_data(data: &[u8]) -> Result<Self, String> {
        if data.len() < 11 {
            return Err("BDS too short".to_string());
        }

        Ok(Grib1BinaryDataSection {
            data: data.to_vec(),
        })
    }

    /// Get section length
    pub fn length(&self) -> usize {
        read_u24_from_bytes(&self.data, 0).unwrap_or(0) as usize
    }

    /// Get flag byte
    pub fn flags(&self) -> u8 {
        self.data[3]
    }

    /// Check if grid point data are spherical harmonics
    pub fn is_spherical_harmonics(&self) -> bool {
        (self.flags() & 0x80) != 0
    }

    /// Check if data are complex packing
    pub fn is_complex_packing(&self) -> bool {
        (self.flags() & 0x40) != 0
    }

    /// Check if data use integer packing
    pub fn is_integer_packing(&self) -> bool {
        (self.flags() & 0x20) != 0
    }

    /// Check if data contain additional flags
    pub fn has_additional_flags(&self) -> bool {
        (self.flags() & 0x10) != 0
    }

    /// Get binary scale factor (E)
    pub fn binary_scale_factor(&self) -> i16 {
        // GRIB1 uses sign-magnitude encoding for signed scale factors.
        read_grib1_sign_magnitude_i16_from_bytes(&self.data, 4).unwrap_or(0)
    }

    /// Get reference value (R) - stored in IBM floating point format in GRIB1
    pub fn reference_value(&self) -> f32 {
        read_ibm_f32_from_bytes(&self.data, 6).unwrap_or(0.0)
    }

    /// Get number of bits per value
    pub fn num_bits(&self) -> u8 {
        self.data[10]
    }

    /// Unpack data values. With a bitmap, returns one value for each of its points, NaN
    /// where it is false; without one, returns `num_values` values.
    pub fn unpack_data(
        &self,
        num_values: usize,
        bitmap: Option<&[bool]>,
    ) -> Result<Vec<f64>, String> {
        let Some(bitmap) = bitmap else {
            return self.unpack(num_values, 0);
        };
        let present = bitmap.iter().filter(|&&is_valid| is_valid).count();
        let mut packed = self.unpack(present, 0)?.into_iter();
        Ok(bitmap
            .iter()
            .map(|&is_valid| {
                is_valid
                    .then(|| packed.next())
                    .flatten()
                    .unwrap_or(f64::NAN)
            })
            .collect())
    }

    /// Unpack the first `count` packed values, or fail if there are not that many. The
    /// result has room for `capacity` values.
    pub(crate) fn unpack(&self, count: usize, capacity: usize) -> Result<Vec<f64>, String> {
        if self.is_spherical_harmonics() || self.is_complex_packing() {
            return Err("Complex/spherical packing not yet supported".to_string());
        }

        let reference = self.reference_value() as f64;
        let num_bits = self.num_bits() as usize;
        if num_bits == 0 {
            // All values are the same (reference value)
            return try_filled(reference, count, capacity).map_err(|e| e.to_string());
        }
        if num_bits > MAX_WIDTH {
            return Err(format!("Invalid number of bits: {num_bits}"));
        }

        // Data starts at byte 11
        let packed = self.data.get(11..).unwrap_or_default();
        let available = packed.len().saturating_mul(8) / num_bits;
        if available < count {
            return Err(format!(
                "BDS holds {available} values where {count} are expected"
            ));
        }

        // Apply Y = R + (X * 2^E)
        // where Y = unpacked value, R = reference, X = packed value, E = binary scale
        let scale_factor = 2.0f64.powi(self.binary_scale_factor() as i32);
        let mut values = try_zeroed(count, capacity).map_err(|e| e.to_string())?;
        unpack_fixed(packed, num_bits, &mut values, |x| {
            reference + (x as f64 * scale_factor)
        });
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper function to convert IEEE float to IBM float bytes for testing
    fn ieee_to_ibm_bytes(value: f32) -> [u8; 4] {
        if value == 0.0 {
            return [0x00, 0x00, 0x00, 0x00];
        }

        let sign = if value < 0.0 { 0x80 } else { 0x00 };
        let abs_value = value.abs() as f64;

        // IBM: (-1)^sign * mantissa * 16^(exponent - 64)
        // Find exponent and mantissa
        let exponent = ((abs_value.log2() / 4.0).ceil() as i32 + 64) as u8;
        let mantissa = (abs_value / 16_f64.powi(exponent as i32 - 64) * (2_f64.powi(24))) as u32;

        [
            sign | (exponent & 0x7F),
            ((mantissa >> 16) & 0xFF) as u8,
            ((mantissa >> 8) & 0xFF) as u8,
            (mantissa & 0xFF) as u8,
        ]
    }

    #[test]
    fn test_bds_parsing() {
        let mut data = vec![0u8; 20];
        data[0..3].copy_from_slice(&[0x00, 0x00, 0x14]); // Length = 20
        data[3] = 0x00; // Flags (simple packing)
        data[4..6].copy_from_slice(&[0x00, 0x00]); // Binary scale = 0
        data[6..10].copy_from_slice(&ieee_to_ibm_bytes(100.0)); // Reference = 100.0 (IBM format)
        data[10] = 8; // 8 bits per value

        let bds = Grib1BinaryDataSection::from_data(&data).unwrap();

        assert_eq!(bds.binary_scale_factor(), 0);
        assert!((bds.reference_value() - 100.0).abs() < 0.01);
        assert_eq!(bds.num_bits(), 8);
        assert!(!bds.is_complex_packing());
    }

    #[test]
    fn test_binary_scale_sign_magnitude_negative() {
        let mut data = vec![0u8; 20];
        data[0..3].copy_from_slice(&[0x00, 0x00, 0x14]); // Length = 20
        data[3] = 0x00; // Flags (simple packing)
        data[4..6].copy_from_slice(&[0x80, 0x05]); // Binary scale = -5 (sign-magnitude)
        data[6..10].copy_from_slice(&ieee_to_ibm_bytes(0.0));
        data[10] = 8;
        let bds = Grib1BinaryDataSection::from_data(&data).unwrap();
        assert_eq!(bds.binary_scale_factor(), -5);
    }

    #[test]
    fn test_simple_unpacking() {
        let mut data = vec![0u8; 14];
        data[0..3].copy_from_slice(&[0x00, 0x00, 0x0E]); // Length
        data[3] = 0x00; // Simple packing
        data[4..6].copy_from_slice(&[0x00, 0x00]); // Binary scale = 0
        data[6..10].copy_from_slice(&ieee_to_ibm_bytes(0.0)); // Reference = 0 (IBM format)
        data[10] = 8; // 8 bits per value
                      // Packed data: 1, 2, 3
        data[11] = 1;
        data[12] = 2;
        data[13] = 3;

        let bds = Grib1BinaryDataSection::from_data(&data).unwrap();
        let unpacked = bds.unpack_data(3, None).unwrap();

        assert_eq!(unpacked.len(), 3);
        assert!((unpacked[0] - 1.0).abs() < 0.01);
        assert!((unpacked[1] - 2.0).abs() < 0.01);
        assert!((unpacked[2] - 3.0).abs() < 0.01);
    }

    #[test]
    fn test_unpacking_applies_bitmap_and_rejects_short_data() {
        let mut data = vec![0u8; 14];
        data[10] = 8;
        data[11..14].copy_from_slice(&[1, 2, 3]);
        let bds = Grib1BinaryDataSection::from_data(&data).unwrap();

        let unpacked = bds
            .unpack_data(4, Some(&[true, false, true, true]))
            .unwrap();
        assert_eq!(unpacked[..1], [1.0]);
        assert!(unpacked[1].is_nan());
        assert_eq!(unpacked[2..], [2.0, 3.0]);

        assert!(bds.unpack_data(4, None).is_err());
        assert!(bds.unpack_data(4, Some(&[true; 4])).is_err());
    }
}
