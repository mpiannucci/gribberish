/// GRIB1 Message
///
/// Represents a complete GRIB1 message with all sections.
use super::{
    binary_data::Grib1BinaryDataSection,
    bitmap::Grib1BitmapSection,
    grid_description::Grib1Grid,
    indicator::Grib1IndicatorSection,
    parameters::{get_level_type_info, get_parameter},
    product_definition::Grib1ProductDefinitionSection,
};
use crate::utils::bitmap::{count_present, expand};
use crate::utils::read_u24_from_bytes;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone)]
pub struct Grib1Message {
    pds: Grib1ProductDefinitionSection,
    grid: Option<Grib1Grid>,
    bitmap: Option<Grib1BitmapSection>,
    bds: Grib1BinaryDataSection,
    _data_offset: usize,   // Offset in original file (reserved for future use)
    message_length: usize, // Store message length directly
}

impl Grib1Message {
    /// Parse a GRIB1 message from data
    pub fn from_data(data: &[u8], offset: usize) -> Result<Self, String> {
        let message = data
            .get(offset..)
            .ok_or("Data too short for GRIB1 message")?;

        // Section 0: Indicator
        let total_length = Grib1IndicatorSection::from_data(message)?.total_length();
        let message = message
            .get(..total_length)
            .ok_or("Incomplete GRIB1 message")?;

        // Find every section before parsing any, because parsing copies them.
        let mut rest = message.get(8..).ok_or("Message too short for PDS")?;

        // Section 1: Product Definition Section (PDS), whose octet 8 says which of the
        // optional sections follow
        let pds = take_section(&mut rest, "PDS")?;
        let present = *pds.get(7).ok_or("PDS too short")?;

        // Section 2: Grid Description Section (GDS) - optional
        let gds = match present & 0x80 {
            0 => None,
            _ => Some(take_section(&mut rest, "GDS")?),
        };

        // Section 3: Bitmap Section (BMS) - optional
        let bms = match present & 0x40 {
            0 => None,
            _ => Some(take_section(&mut rest, "BMS")?),
        };

        // Section 4: Binary Data Section (BDS)
        let bds = take_section(&mut rest, "BDS")?;

        let grid = gds.map(Grib1Grid::from_data).transpose()?;
        let pds = Grib1ProductDefinitionSection::from_data(pds)?;
        let bitmap = bms.map(Grib1BitmapSection::from_data).transpose()?;
        let bds = Grib1BinaryDataSection::from_data(bds)?;

        Ok(Grib1Message {
            pds,
            grid,
            bitmap,
            bds,
            _data_offset: offset,
            message_length: total_length,
        })
    }

    /// Get total message length
    pub fn length(&self) -> usize {
        self.message_length
    }

    /// Get reference date/time
    pub fn reference_datetime(&self) -> Result<DateTime<Utc>, String> {
        self.pds.reference_datetime()
    }

    /// Get forecast date/time
    pub fn forecast_datetime(&self) -> Result<DateTime<Utc>, String> {
        self.pds.forecast_datetime()
    }

    /// Get parameter information
    pub fn parameter(&self) -> Option<(String, String, String)> {
        let center = self.pds.center_id();
        let table_version = self.pds.parameter_table_version();
        let param_num = self.pds.parameter();

        get_parameter(center, table_version, param_num).map(|p| {
            (
                p.abbreviation.to_string(),
                p.name.to_string(),
                p.units.to_string(),
            )
        })
    }

    /// Get level type and value
    pub fn level_info(&self) -> (String, f64, String) {
        let level_type = self.pds.level_type();
        let (type_name, units) = get_level_type_info(level_type);

        let level_value = match level_type {
            100 => {
                // Isobaric - value is in hPa
                self.pds.level_value() as f64
            }
            111 => {
                // Depth below surface: first level byte is the level value.
                self.pds.level_1() as f64
            }
            112 => {
                // Layer between depths: use top-of-layer for primary value.
                self.pds.level_1() as f64
            }
            103 | 105 => {
                // Fixed height above ground - value is in meters
                self.pds.level_value() as f64
            }
            _ => {
                // For layer types, use level_1 and level_2
                if self.pds.level_1() != 0 || self.pds.level_2() != 0 {
                    (self.pds.level_1() as u16 * 256 + self.pds.level_2() as u16) as f64
                } else {
                    0.0
                }
            }
        };

        (type_name.to_string(), level_value, units.to_string())
    }

    /// Get grid dimensions
    pub fn grid_shape(&self) -> (usize, usize) {
        self.grid.as_ref().map(|g| g.dimensions()).unwrap_or((0, 0))
    }

    /// Get a reference to the grid description
    pub fn grid(&self) -> Option<&Grib1Grid> {
        self.grid.as_ref()
    }

    /// Get latitude values
    pub fn latitudes(&self) -> Vec<f64> {
        self.grid
            .as_ref()
            .map(|g| g.latitudes())
            .unwrap_or_default()
    }

    /// Get longitude values
    pub fn longitudes(&self) -> Vec<f64> {
        self.grid
            .as_ref()
            .map(|g| g.longitudes())
            .unwrap_or_default()
    }

    /// Extract data values
    pub fn data(&self) -> Result<Vec<f64>, String> {
        let (ni, nj) = self.grid_shape();
        let num_points = ni.saturating_mul(nj);

        if num_points == 0 {
            return Err("Grid dimensions not available".to_string());
        }

        let mut values = match self.bitmap.as_ref().and_then(|bms| bms.bitmap()) {
            None => self.bds.unpack(num_points, 0)?,
            Some(bitmap) => {
                if bitmap.len() < num_points.div_ceil(8) {
                    return Err(format!("Bitmap is too short for {num_points} grid points"));
                }
                let present = count_present(bitmap, num_points);
                let mut values = self.bds.unpack(present, num_points)?;
                expand(&mut values, bitmap, num_points, present);
                values
            }
        };

        // Apply decimal scale factor: Y_final = Y_unpacked / 10^D
        let decimal_scale = self.pds.decimal_scale_factor();
        if decimal_scale != 0 {
            let scale_divisor = 10_f64.powi(decimal_scale as i32);
            for value in values.iter_mut() {
                *value /= scale_divisor;
            }
        }

        Ok(values)
    }

    /// Get center ID
    pub fn center_id(&self) -> u8 {
        self.pds.center_id()
    }

    /// Get generating process ID
    pub fn generating_process_id(&self) -> u8 {
        self.pds.generating_process_id()
    }

    /// Check if this message is part of the ECMWF file
    pub fn is_ecmwf(&self) -> bool {
        self.center_id() == 98
    }

    /// Ensemble member number, if this is an ECMWF ensemble product.
    pub fn ensemble_number(&self) -> Option<u8> {
        self.pds.ensemble_number()
    }

    /// Total number of forecasts in the ensemble, if applicable.
    pub fn number_of_ensemble_members(&self) -> Option<u8> {
        self.pds.number_of_ensemble_members()
    }
}

/// Split a section, which starts with its 24-bit length, off the front of `rest`.
fn take_section<'a>(rest: &mut &'a [u8], name: &str) -> Result<&'a [u8], String> {
    let length = read_u24_from_bytes(rest, 0)
        .ok_or_else(|| format!("Message too short for {name}"))? as usize;
    if length > rest.len() {
        return Err(format!("Incomplete {name}"));
    }
    let (section, after) = rest.split_at(length);
    *rest = after;
    Ok(section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_split_by_length() {
        let data = [0, 0, 5, 1, 2, 0, 0, 3, 0, 0, 9];
        let mut rest = &data[..];
        assert_eq!(take_section(&mut rest, "PDS").unwrap(), [0, 0, 5, 1, 2]);
        assert_eq!(take_section(&mut rest, "GDS").unwrap(), [0, 0, 3]);
        assert!(take_section(&mut rest, "BMS").is_err());
        assert!(take_section(&mut &data[..2], "PDS").is_err());
    }
}
