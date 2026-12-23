use super::grib_section::GribSection;
use crate::{
    templates::grid_definition::{
        GridDefinitionTemplate, LambertConformalTemplate, LatLngTemplate, MercatorTemplate,
        PolarStereographicTemplate,
    },
    utils::{read_u16_from_bytes, read_u32_from_bytes, read_u8_from_bytes},
};
use gribberish_macros::{DisplayDescription, FromValue};

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue)]
pub enum GridSource {
    #[description = "specified in code"]
    Code = 0,
    Predetermined = 1,
    #[description = "not applicable"]
    NotApplicable = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue)]
pub enum NumberListInterpretation {
    #[description = "no appended list"]
    None = 0,
    #[description = "Numbers define number of points corresponding to full coordinate circles (i.e. parallels).  Coordinate values on each circle are multiple of the circle mesh, and extreme coordinate values given in grid definition may not be reached in all rows."]
    Parallels = 1,
    #[description = "Numbers define number of points corresponding to coordinate lines delimited by extreme coordinate values given in grid definition which are present in each row."]
    CoordinateLines = 2,
    #[description = "Numbers define the actual latitudes for each row in the grid. The list of numbers are integer values of the valid latitudes in microdegrees (scale by 106) or in unit equal to the ratio of the basic angle and the subdivisions number for each row, in the same order as specified in the 'scanning mode flag' (bit no. 2)"]
    ActualLatitudes = 3,
    Missing = 255,
}

pub struct GridDefinitionSection<'a> {
    data: &'a [u8],
}

impl<'a> GridDefinitionSection<'a> {
    pub fn from_data(data: &'a [u8]) -> Self {
        GridDefinitionSection { data }
    }

    pub fn grid_source(&self) -> GridSource {
        read_u8_from_bytes(self.data, 5).unwrap_or(u8::MAX).into()
    }

    pub fn data_point_count(&self) -> usize {
        read_u32_from_bytes(self.data, 6).unwrap_or(0) as usize
    }

    pub fn optional_defining_number(&self) -> u8 {
        read_u8_from_bytes(self.data, 10).unwrap_or(u8::MAX)
    }

    pub fn defining_number_interpretation(&self) -> NumberListInterpretation {
        read_u8_from_bytes(self.data, 11).unwrap_or(u8::MAX).into()
    }

    pub fn grid_definition_template_number(&self) -> u16 {
        read_u16_from_bytes(self.data, 12).unwrap_or(0)
    }

    pub fn grid_definition_template(&self) -> Option<Box<dyn GridDefinitionTemplate>> {
        let template_number = self.grid_definition_template_number();
        // The templates read their fields at fixed offsets.
        let minimum_length = match template_number {
            0 | 10 => 72,
            20 => 65,
            30 => 81,
            _ => return None,
        };
        if self.data.len() < minimum_length {
            return None;
        }
        match template_number {
            0 => Some(Box::new(LatLngTemplate::new(self.data.to_vec()))),
            10 => Some(Box::new(MercatorTemplate::new(self.data.to_vec()))),
            20 => Some(Box::new(PolarStereographicTemplate::new(
                self.data.to_vec(),
            ))),
            30 => Some(Box::new(LambertConformalTemplate::new(self.data.to_vec()))),
            _ => None,
        }
    }
}

impl<'a> GribSection for GridDefinitionSection<'a> {
    fn len(&self) -> usize {
        read_u32_from_bytes(self.data, 0).unwrap_or(0) as usize
    }

    fn number(&self) -> u8 {
        read_u8_from_bytes(self.data, 4).unwrap_or(0)
    }
}
