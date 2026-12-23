use super::grib_section::GribSection;
use crate::{
    templates::grid_definition::{
        GridDefinitionTemplate, LambertConformalTemplate, LatLngTemplate, MercatorTemplate,
        PolarStereographicTemplate,
    },
    utils::{read_u16_from_bytes, read_u32_from_bytes},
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
        self.data[5].into()
    }

    pub fn data_point_count(&self) -> usize {
        read_u32_from_bytes(self.data, 6).unwrap_or(0) as usize
    }

    pub fn optional_defining_number(&self) -> u8 {
        self.data[10]
    }

    pub fn defining_number_interpretation(&self) -> NumberListInterpretation {
        self.data[11].into()
    }

    /// Number of points in a row if the values are stored row by row and every second row runs in
    /// the opposite direction to the first (bit 4 of the scanning mode), as in NOAA's NDFD and
    /// National Blend of Models files. `None` for all other grids, also for those with shifted
    /// rows or with rows of different lengths.
    pub fn alternating_row_length(&self) -> Option<usize> {
        let scanning_mode = match self.data.get(12..14)? {
            [0, 0] => self.data.get(71)?,
            [0, 10] => self.data.get(59)?,
            [0, 20] | [0, 30] => self.data.get(64)?,
            _ => return None,
        };
        // The first two bits are the direction of the first row and of the columns
        if scanning_mode & 0b0011_1111 != 0b0001_0000 || self.optional_defining_number() != 0 {
            return None;
        }

        let row_length = read_u32_from_bytes(self.data, 30)? as usize;
        let row_count = read_u32_from_bytes(self.data, 34)? as usize;
        let fills_grid = row_length.checked_mul(row_count) == Some(self.data_point_count());
        (row_length > 0 && fills_grid).then_some(row_length)
    }

    pub fn grid_definition_template_number(&self) -> u16 {
        read_u16_from_bytes(self.data, 12).unwrap_or(0)
    }

    pub fn grid_definition_template(&self) -> Option<Box<dyn GridDefinitionTemplate>> {
        let template_number = self.grid_definition_template_number();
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
        read_u32_from_bytes(&self.data[0..4], 0).unwrap_or(0) as usize
    }

    fn number(&self) -> u8 {
        self.data[4]
    }
}
