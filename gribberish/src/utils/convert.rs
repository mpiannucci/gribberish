use chrono::{DateTime, TimeZone, Utc};

/// `N` bytes starting at `offset`, or `None` if they are not all present.
#[inline(always)]
fn read_array<const N: usize>(data: &[u8], offset: usize) -> Option<[u8; N]> {
    data.get(offset..)?.first_chunk::<N>().copied()
}

pub fn read_u8_from_bytes(data: &[u8], offset: usize) -> Option<u8> {
    data.get(offset).copied()
}

/// Read a GRIB2 timestamp: a two octet year, then month, day, hour, minute and second.
/// `None` if it is out of bounds or not a real date.
pub fn read_datetime_from_bytes(data: &[u8], offset: usize) -> Option<DateTime<Utc>> {
    let year = read_u16_from_bytes(data, offset)?;
    let [month, day, hour, minute, second] = read_array(data, offset.checked_add(2)?)?;
    Utc.with_ymd_and_hms(
        year.into(),
        month.into(),
        day.into(),
        hour.into(),
        minute.into(),
        second.into(),
    )
    .single()
}

pub fn read_u16_from_bytes(data: &[u8], offset: usize) -> Option<u16> {
    read_array(data, offset).map(u16::from_be_bytes)
}

/// Read a GRIB1 signed 16-bit value encoded as sign-magnitude.
/// Bit 1 is sign and bits 2-16 are magnitude (WMO GRIB1 convention).
pub fn read_grib1_sign_magnitude_i16_from_bytes(data: &[u8], offset: usize) -> Option<i16> {
    let raw = read_u16_from_bytes(data, offset)?;
    let sign = (raw & 0x8000) != 0;
    let magnitude = (raw & 0x7FFF) as i16;
    Some(if sign { -magnitude } else { magnitude })
}

pub fn read_u24_from_bytes(data: &[u8], offset: usize) -> Option<u32> {
    let [a, b, c] = read_array(data, offset)?;
    Some(u32::from_be_bytes([0, a, b, c]))
}

pub fn read_u32_from_bytes(data: &[u8], offset: usize) -> Option<u32> {
    read_array(data, offset).map(u32::from_be_bytes)
}

/// Read a two's complement signed 32-bit value.
///
/// Most signed GRIB fields use sign-magnitude (see the `as_signed` macro), but the
/// forecast time in section 4 is written in two's complement by NCEP when the
/// statistical time interval starts before the reference time.
pub fn read_i32_from_bytes(data: &[u8], offset: usize) -> Option<i32> {
    read_array(data, offset).map(i32::from_be_bytes)
}

pub fn read_u64_from_bytes(data: &[u8], offset: usize) -> Option<u64> {
    read_array(data, offset).map(u64::from_be_bytes)
}

pub fn read_f32_from_bytes(data: &[u8], offset: usize) -> Option<f32> {
    read_array(data, offset).map(f32::from_be_bytes)
}

/// Read an IBM floating point value (used in GRIB1)
/// IBM float format: (-1)^sign * 0.mantissa * 16^(exponent - 64)
pub fn read_ibm_f32_from_bytes(data: &[u8], offset: usize) -> Option<f32> {
    let bytes: [u8; 4] = read_array(data, offset)?;

    // Extract sign bit (bit 0)
    let sign = (bytes[0] & 0x80) != 0;

    // Extract exponent (bits 1-7)
    let exponent = (bytes[0] & 0x7F) as i32;

    // Extract mantissa (bits 8-31)
    let mantissa = ((bytes[1] as u32) << 16) | ((bytes[2] as u32) << 8) | (bytes[3] as u32);

    // Handle zero
    if mantissa == 0 {
        return Some(0.0);
    }

    // Convert to IEEE float
    // IBM: value = mantissa * 16^(exponent - 64) / 2^24
    // Simplify: 16^(exponent - 64) = 2^(4 * (exponent - 64))
    let power = 4 * (exponent - 64);
    let mut value = (mantissa as f64) * 2_f64.powi(power - 24);

    if sign {
        value = -value;
    }

    Some(value as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_twos_complement_i32() {
        // NCEP writes negative GRIB2 forecast times in two's complement:
        // 0xfffffff9 is the -7 hour interval start in NAQFC daily maximum products.
        assert_eq!(read_i32_from_bytes(&[0xff, 0xff, 0xff, 0xf9], 0), Some(-7));
        assert_eq!(read_i32_from_bytes(&[0x00, 0x00, 0x00, 0x17], 0), Some(23));
        assert_eq!(read_i32_from_bytes(&[0x00, 0x00, 0x00, 0x00], 0), Some(0));
    }

    #[test]
    fn returns_none_when_out_of_bounds() {
        assert_eq!(read_i32_from_bytes(&[0x00, 0x00, 0x00], 0), None);
        assert_eq!(read_i32_from_bytes(&[0x00, 0x00, 0x00, 0x01], 1), None);
        assert_eq!(read_u8_from_bytes(&[], 0), None);
        assert_eq!(read_u16_from_bytes(&[0x00], 0), None);
        assert_eq!(read_u24_from_bytes(&[0x00; 3], usize::MAX), None);
        assert_eq!(read_u32_from_bytes(&[0x00; 4], usize::MAX - 1), None);
        assert_eq!(read_u64_from_bytes(&[0x00; 8], 1), None);
        assert_eq!(read_f32_from_bytes(&[], 0), None);
        assert_eq!(read_ibm_f32_from_bytes(&[0x00; 4], 1), None);
    }

    #[test]
    fn timestamps_that_do_not_exist_are_none() {
        let date = [0x07, 0xe8, 2, 29, 23, 59, 58];
        assert_eq!(
            read_datetime_from_bytes(&date, 0),
            Utc.with_ymd_and_hms(2024, 2, 29, 23, 59, 58).single()
        );
        assert_eq!(read_datetime_from_bytes(&date, 1), None);
        for (index, invalid) in [(1, 0xe7), (2, 0), (2, 13), (3, 30), (4, 24), (5, 60)] {
            let mut date = date;
            date[index] = invalid;
            assert_eq!(read_datetime_from_bytes(&date, 0), None);
        }
    }
}
