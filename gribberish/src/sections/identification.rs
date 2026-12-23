use super::grib_section::GribSection;
use crate::utils::{
    read_datetime_from_bytes, read_u16_from_bytes, read_u32_from_bytes, read_u8_from_bytes,
};
use chrono::prelude::*;
use gribberish_macros::{DisplayDescription, FromValue};

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue)]
pub enum ReferenceDataSignificance {
    Analysis = 0,
    #[description = "start of forecast"]
    StartOfForecast = 1,
    #[description = "verifying time of forecast"]
    VerifyingTimeOfForecast = 2,
    #[description = "observation time"]
    ObservationTime = 3,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue)]
pub enum ProductionStatus {
    Operational = 0,
    #[description = "operational test"]
    OperationalTest = 1,
    Research = 2,
    ReAnalysis = 3,
    #[description = "TIGGE"]
    TIGGE = 4,
    #[description = "TIGGE test"]
    TIGGETest = 5,
    #[description = "s2s operational"]
    S2SOperational = 6,
    #[description = "s2s test"]
    S2STest = 7,
    #[description = "UERRA"]
    UERRA = 8,
    #[description = "UERRA test"]
    UERRATest = 9,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue)]
pub enum GribDataType {
    Analysis = 0,
    Forecast = 1,
    #[description = "analysis and forecast"]
    AnalysisAndForecast = 2,
    #[description = "control forecast"]
    ControlForecast = 3,
    #[description = "perturbed forecast"]
    PerturbedForecast = 4,
    #[description = "control and perturbed forecast"]
    ControlAndPerturbedForecast = 5,
    #[description = "processed satellite observations"]
    ProcessedSatelliteObservations = 6,
    #[description = "processed radar observations"]
    ProcessedRadarObservations = 7,
    #[description = "event probability"]
    EventProbability = 8,
    Experimental = 192,
    Missing = 255,
}

pub struct IdentificationSection<'a> {
    data: &'a [u8],
}

impl<'a> IdentificationSection<'a> {
    pub fn from_data(data: &'a [u8]) -> Self {
        IdentificationSection { data }
    }

    /// Originating centre (WMO Common Code Table C-11), e.g. 7 for NCEP or 98 for ECMWF.
    pub fn originating_centre(&self) -> u16 {
        read_u16_from_bytes(self.data, 5).unwrap_or(u16::MAX)
    }

    pub fn originating_subcentre(&self) -> u16 {
        read_u16_from_bytes(self.data, 7).unwrap_or(u16::MAX)
    }

    pub fn master_tables_version(&self) -> u8 {
        read_u8_from_bytes(self.data, 9).unwrap_or(u8::MAX)
    }

    pub fn local_tables_version(&self) -> u8 {
        read_u8_from_bytes(self.data, 10).unwrap_or(u8::MAX)
    }

    pub fn reference_date_significance(&self) -> ReferenceDataSignificance {
        read_u8_from_bytes(self.data, 11).unwrap_or(u8::MAX).into()
    }

    /// # Panics
    ///
    /// If the file holds a date that does not exist. Use
    /// [`try_reference_date`](Self::try_reference_date) for untrusted files.
    pub fn reference_date(&self) -> DateTime<Utc> {
        self.try_reference_date()
            .expect("reference date does not exist")
    }

    /// The reference date, or `None` if the file holds a date that does not exist.
    pub fn try_reference_date(&self) -> Option<DateTime<Utc>> {
        read_datetime_from_bytes(self.data, 12)
    }

    pub fn production_status(&self) -> ProductionStatus {
        read_u8_from_bytes(self.data, 19).unwrap_or(u8::MAX).into()
    }

    pub fn data_type(&self) -> GribDataType {
        read_u8_from_bytes(self.data, 20).unwrap_or(u8::MAX).into()
    }
}

impl<'a> GribSection for IdentificationSection<'a> {
    fn len(&self) -> usize {
        read_u32_from_bytes(self.data, 0).unwrap_or(0) as usize
    }

    fn number(&self) -> u8 {
        read_u8_from_bytes(self.data, 4).unwrap_or(0)
    }
}
