use super::bitmap::BitmapSection;
use super::data::DataSection;
use super::data_representation::DataRepresentationSection;
use super::end::EndSection;
use super::grib_section::GribSection;
use super::grid_definition::GridDefinitionSection;
use super::identification::IdentificationSection;
use super::indicator::IndicatorSection;
use super::local_use::LocalUseSection;
use super::product_definition::ProductDefinitionSection;
use crate::utils::read_u32_from_bytes;

pub enum Section<'a> {
    Indicator(IndicatorSection<'a>),
    Identification(IdentificationSection<'a>),
    LocalUse(LocalUseSection<'a>),
    GridDefinition(GridDefinitionSection<'a>),
    ProductDefinition(ProductDefinitionSection<'a>),
    DataRepresentation(DataRepresentationSection<'a>),
    Bitmap(BitmapSection<'a>),
    Data(DataSection<'a>),
    End(EndSection<'a>),
}

impl<'a> Section<'a> {
    /// The section starting at `offset`, or `None` if it does not fit in `data`, is
    /// shorter than its fixed fields, or has an unknown number.
    pub fn from_data(data: &'a [u8], offset: usize) -> Option<Section<'a>> {
        let (number, section_data) = split_section(data, offset)?;
        match number {
            0 => Some(Section::Indicator(IndicatorSection::from_data(
                section_data,
            ))),
            1 => Some(Section::Identification(IdentificationSection::from_data(
                section_data,
            ))),
            2 => Some(Section::LocalUse(LocalUseSection::from_data(section_data))),
            3 => Some(Section::GridDefinition(GridDefinitionSection::from_data(
                section_data,
            ))),
            4 => Some(Section::ProductDefinition(
                ProductDefinitionSection::from_data(section_data),
            )),
            5 => Some(Section::DataRepresentation(
                DataRepresentationSection::from_data(section_data),
            )),
            6 => Some(Section::Bitmap(BitmapSection::from_data(section_data))),
            7 => Some(Section::Data(DataSection::from_data(section_data))),
            8 => Some(Section::End(EndSection::from_data(section_data))),
            _ => None,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Section::Indicator(indicator) => indicator.len(),
            Section::Identification(identification) => identification.len(),
            Section::LocalUse(local_use) => local_use.len(),
            Section::GridDefinition(grid_definition) => grid_definition.len(),
            Section::ProductDefinition(product_definition) => product_definition.len(),
            Section::DataRepresentation(data_representation) => data_representation.len(),
            Section::Bitmap(bitmap) => bitmap.len(),
            Section::Data(data) => data.len(),
            Section::End(end) => end.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn number(&self) -> u8 {
        match self {
            Section::Indicator(indicator) => indicator.number(),
            Section::Identification(identification) => identification.number(),
            Section::LocalUse(local_use) => local_use.number(),
            Section::GridDefinition(grid_definition) => grid_definition.number(),
            Section::ProductDefinition(product_definition) => product_definition.number(),
            Section::DataRepresentation(data_representation) => data_representation.number(),
            Section::Bitmap(bitmap) => bitmap.number(),
            Section::Data(data) => data.number(),
            Section::End(end) => end.number(),
        }
    }
}

// TODO: IMPL TRY FROMS FOR INNER TYPES HERE

/// The number and bytes of the section starting at `offset`.
fn split_section(data: &[u8], offset: usize) -> Option<(u8, &[u8])> {
    let rest = data.get(offset..)?;
    let (number, length) = if IndicatorSection::is_indicator_section(rest, 0) {
        (0, 16)
    } else if EndSection::is_end_section(rest, 0) {
        (8, 4)
    } else {
        let length = read_u32_from_bytes(rest, 0)? as usize;
        (*rest.get(4)?, length)
    };
    // Every section must be long enough for the fields that are always present. This
    // also guarantees progress when iterating.
    let minimum = match number {
        0 => 16,
        1 => 21,
        3 => 14,
        4 => 9,
        5 => 11,
        6 => 6,
        8 => 4,
        _ => 5,
    };
    if length < minimum {
        return None;
    }
    Some((number, rest.get(..length)?))
}

pub struct SectionIterator<'a> {
    pub data: &'a [u8],
    pub offset: usize,
}

impl<'a> Iterator for SectionIterator<'a> {
    type Item = Section<'a>;

    fn next(&mut self) -> Option<Section<'a>> {
        let (_, section_data) = split_section(self.data, self.offset)?;
        let section = Section::from_data(self.data, self.offset)?;
        self.offset += section_data.len();
        Some(section)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_section_lengths_end_the_iteration() {
        // Zero, shorter than a header, shorter than the section's own fields, and
        // longer than the data
        for length in [0u32, 4, 20, 22, u32::MAX] {
            let mut data = vec![0u8; 21];
            data[..4].copy_from_slice(&length.to_be_bytes());
            data[4] = 1;
            let sections = SectionIterator {
                data: &data,
                offset: 0,
            };
            assert_eq!(sections.count(), 0, "length {length}");
            assert!(Section::from_data(&data, 0).is_none());
        }
        assert!(Section::from_data(&[0; 21], usize::MAX).is_none());
        assert!(Section::from_data(b"777", 0).is_none());
    }

    #[test]
    fn sections_may_end_exactly_at_the_end_of_the_data() {
        let mut data = vec![0, 0, 0, 5, 2];
        data.extend_from_slice(b"7777");
        let sections = SectionIterator {
            data: &data,
            offset: 0,
        };
        assert_eq!(sections.map(|s| s.number()).collect::<Vec<_>>(), [2, 8]);
    }
}
