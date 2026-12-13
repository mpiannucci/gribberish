//! GRIB2 parameter tables (code table 4.2).
//!
//! Disciplines, categories and parameter numbers 0-191 are defined by WMO and
//! mean the same thing for every producer. Values 192-254 are reserved for local
//! use, so the same triple means different things depending on the originating
//! centre in the identification section. [`parameter`] and [`category`]
//! therefore resolve local values against the producing centre's own table.
use gribberish_types::Parameter;

/// Resolves `$number` in the parameter table `$table`. Numbers the table does
/// not define land on its `Missing` fallback variant and resolve to `None`.
macro_rules! lookup {
    ($table:ident, $number:expr) => {
        match $table::from($number) {
            $table::Missing => None,
            known => Some(Parameter::from(known)),
        }
    };
}

use self::{
    ecmwf::{ecmwf_category, ecmwf_parameter},
    hydrology::{hydrology_category, hydrology_parameter},
    land_surface::{land_surface_category, land_surface_parameter},
    meteorological::{meteorological_category, meteorological_parameter},
    ncep::{ncep_category, ncep_parameter},
    oceanographic::{oceanographic_category, oceanographic_parameter},
    space::space_category,
};

pub mod ecmwf;
pub mod hydrology;
pub mod land_surface;
pub mod meteorological;
pub mod mrms;
pub mod ncep;
pub mod oceanographic;
pub mod space;

/// Originating centre: US National Centers for Environmental Prediction.
pub const NCEP: u16 = 7;
/// Originating centre: European Centre for Medium-Range Weather Forecasts.
pub const ECMWF: u16 = 98;

/// NOAA originating centres that encode local values with NCEP's tables: NCEP,
/// the NWS Telecommunications Gateway (NDFD), other NWS offices and NOAA OAR
/// (MRMS).
pub const NOAA_CENTRES: [u16; 4] = [NCEP, 8, 9, 161];

#[allow(dead_code)]
pub trait ProductDiscipline {
    fn from_category_parameter(category: u8, parameter: u8) -> Self;

    fn parameter(&self) -> Option<Parameter>;
}

fn is_local(value: u8) -> bool {
    (192..255).contains(&value)
}

pub fn category(centre: u16, discipline: u8, category: u8) -> &'static str {
    if is_local(discipline) || is_local(category) {
        return match centre {
            ECMWF => ecmwf_category(discipline, category),
            c if NOAA_CENTRES.contains(&c) => ncep_category(discipline, category),
            _ => "other",
        };
    }

    match discipline {
        0 => meteorological_category(category),
        1 => hydrology_category(category),
        2 => land_surface_category(category),
        3 => space_category(category),
        10 => oceanographic_category(category),
        _ => "",
    }
}

/// Looks up a GRIB2 parameter. WMO values resolve for every centre; local values
/// (192-254 in any of the three fields) resolve only against the table of a
/// centre we know, so they are never mislabelled with another centre's meaning.
pub fn parameter(centre: u16, discipline: u8, category: u8, number: u8) -> Option<Parameter> {
    if is_local(discipline) || is_local(category) || is_local(number) {
        return match centre {
            ECMWF => ecmwf_parameter(discipline, category, number),
            c if NOAA_CENTRES.contains(&c) => ncep_parameter(discipline, category, number),
            _ => None,
        };
    }

    match discipline {
        0 => meteorological_parameter(category, number),
        1 => hydrology_parameter(category, number),
        2 => land_surface_parameter(category, number),
        10 => oceanographic_parameter(category, number),
        _ => None,
    }
}

/// Placeholder for a parameter no known table defines, so the message is still
/// read and stays distinguishable from other unknown parameters.
pub fn unknown_parameter(discipline: u8, category: u8, number: u8) -> Parameter {
    Parameter {
        name: format!("unknown parameter ({discipline}, {category}, {number})"),
        abbrev: format!("var{discipline}_{category}_{number}"),
        unit: "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_parameters_resolve_by_centre() {
        // (0, 6, 192) is ECMWF's total cloud cover; NCEP doesn't define it here.
        assert_eq!(parameter(ECMWF, 0, 6, 192).unwrap().abbrev, "TCC");
        assert!(parameter(NCEP, 0, 6, 192).is_none());
        // (0, 6, 193) is NCEP's cloud work function, unknown to ECMWF.
        assert_eq!(parameter(NCEP, 0, 6, 193).unwrap().abbrev, "CWORK");
        assert!(parameter(ECMWF, 0, 6, 193).is_none());
        // Local values from an unknown centre never resolve; WMO values always do.
        assert!(parameter(85, 0, 6, 193).is_none());
        assert_eq!(parameter(85, 0, 0, 0).unwrap().abbrev, "TMP");
        // Undefined WMO numbers are unknown rather than "missing".
        assert!(parameter(NCEP, 0, 0, 190).is_none());
    }
}
