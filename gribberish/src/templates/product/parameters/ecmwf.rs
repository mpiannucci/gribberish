//! ECMWF local GRIB2 parameters (originating centre 98).
//!
//! ECMWF uses the local range in two ways:
//! - numbers 192-254 within WMO categories, as listed in the enums below;
//! - the local discipline 192, where the category is the GRIB1 table number
//!   (category=128 maps to ECMWF GRIB1 table 128) and the parameter number is
//!   the GRIB1 parameter number within that table.
//!
//! Reference: ecCodes localConcepts definitions at
//! https://github.com/ecmwf/eccodes/tree/develop/definitions/grib2/localConcepts/ecmf/
use crate::grib1::ecmwf_table_128::ECMWF_TABLE_128;
use crate::grib1::ecmwf_table_140::ECMWF_TABLE_140;
use crate::grib1::ecmwf_table_228::ECMWF_TABLE_228;
use gribberish_macros::{DisplayDescription, FromValue, ToParameter};
use gribberish_types::Parameter;

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum EcmwfMoistureProduct {
    #[description = "snowfall"]
    #[abbrev = "SF"]
    #[unit = "m"]
    SnowfallEcmwf = 198,
    #[description = "snow depth water equivalent"]
    #[abbrev = "SD"]
    #[unit = "m"]
    SnowDepthWaterEquivalent = 254,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum EcmwfCloudProduct {
    #[description = "total cloud cover"]
    #[abbrev = "TCC"]
    #[unit = "proportion"]
    TotalCloudCoverEcmwf = 192,
    #[description = "medium cloud cover"]
    #[abbrev = "MCC"]
    #[unit = "proportion"]
    MediumCloudCoverEcmwf = 194,
    #[description = "high cloud cover"]
    #[abbrev = "HCC"]
    #[unit = "proportion"]
    HighCloudCoverEcmwf = 195,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum EcmwfPhysicalAtmosphericProperties {
    #[description = "snow albedo"]
    #[abbrev = "ASN"]
    #[unit = "proportion"]
    SnowAlbedo = 192,
    Missing = 255,
}

pub fn ecmwf_parameter(discipline: u8, category: u8, number: u8) -> Option<Parameter> {
    match (discipline, category) {
        (0, 1) => lookup!(EcmwfMoistureProduct, number),
        (0, 6) => lookup!(EcmwfCloudProduct, number),
        (0, 19) => lookup!(EcmwfPhysicalAtmosphericProperties, number),
        (192, _) => ecmwf_local_parameter(category, number),
        _ => None,
    }
}

pub fn ecmwf_category(discipline: u8, category: u8) -> &'static str {
    match discipline {
        192 => ecmwf_local_category(category),
        _ => "other",
    }
}

/// Look up an ECMWF local parameter from discipline=192 GRIB2 messages.
/// The category corresponds to the GRIB1 table number.
pub fn ecmwf_local_parameter(category: u8, parameter: u8) -> Option<Parameter> {
    let table: &[(u8, &str, &str, &str)] = match category {
        128 => ECMWF_TABLE_128,
        140 => ECMWF_TABLE_140,
        228 => ECMWF_TABLE_228,
        _ => return None,
    };

    table
        .iter()
        .find(|(num, _, _, _)| *num == parameter)
        .map(|(_, abbrev, name, unit)| Parameter {
            name: name.to_string(),
            abbrev: abbrev.to_string(),
            unit: unit.to_string(),
        })
}

pub fn ecmwf_local_category(category: u8) -> &'static str {
    match category {
        128 => "ecmwf table 128",
        140 => "ecmwf table 140",
        228 => "ecmwf table 228",
        _ => "ecmwf local",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ecmwf_discipline_192_table_128() {
        // ECMWF GRIB2 discipline=192, category=128 mirrors GRIB1 table 128
        // e.g., param 139 = Soil temperature level 1
        let stl1 = ecmwf_local_parameter(128, 139).unwrap();
        assert_eq!(stl1.abbrev, "stl1");
        assert!(stl1.name.contains("Soil temperature level 1"));

        // param 39 = Volumetric soil water layer 1
        let swvl1 = ecmwf_local_parameter(128, 39).unwrap();
        assert_eq!(swvl1.abbrev, "swvl1");

        // param 34 = Sea surface temperature
        let sst = ecmwf_local_parameter(128, 34).unwrap();
        assert_eq!(sst.abbrev, "sst");
    }

    #[test]
    fn test_ecmwf_discipline_192_table_140() {
        // ECMWF GRIB2 discipline=192, category=140 mirrors GRIB1 table 140 (waves)
        let swh = ecmwf_local_parameter(140, 229).unwrap();
        assert_eq!(swh.abbrev, "swh");
    }

    #[test]
    fn test_ecmwf_discipline_192_table_228() {
        // ECMWF GRIB2 discipline=192, category=228 mirrors GRIB1 table 228
        let ssrdc = ecmwf_local_parameter(228, 129).unwrap();
        assert_eq!(ssrdc.abbrev, "ssrdc");

        let tp = ecmwf_local_parameter(228, 228).unwrap();
        assert_eq!(tp.abbrev, "tp");
        assert_eq!(tp.unit, "kg m-2");
    }

    #[test]
    fn test_ecmwf_discipline_192_dispatch() {
        use crate::templates::product::parameters::{parameter, ECMWF};

        // Verify discipline=192 is wired into the top-level dispatch
        let p = parameter(ECMWF, 192, 128, 139).unwrap();
        assert_eq!(p.abbrev, "stl1");

        // Unknown category returns None
        assert!(parameter(ECMWF, 192, 99, 0).is_none());
    }
}
