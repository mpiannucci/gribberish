use super::grib_section::GribSection;

fn validate_end_section(data: &[u8]) -> bool {
    data.starts_with(b"7777")
}

pub struct EndSection<'a> {
    data: &'a [u8],
}

impl<'a> EndSection<'a> {
    pub fn from_data(data: &'a [u8]) -> Self {
        EndSection { data }
    }

    pub fn is_end_section(data: &[u8], offset: usize) -> bool {
        data.get(offset..).is_some_and(validate_end_section)
    }

    pub fn valid(&self) -> bool {
        validate_end_section(self.data)
    }
}

impl<'a> GribSection for EndSection<'a> {
    fn len(&self) -> usize {
        4
    }

    fn number(&self) -> u8 {
        8
    }
}
