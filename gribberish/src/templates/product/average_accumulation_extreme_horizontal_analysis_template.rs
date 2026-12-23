use crate::templates::template::{Template, TemplateType};
use crate::utils::{
    read_datetime_from_bytes, read_i32_from_bytes, read_u16_from_bytes, read_u32_from_bytes,
    read_u8_from_bytes,
};
use chrono::prelude::*;

use super::product_template::ProductTemplate;
use super::tables::{
    FixedSurfaceType, GeneratingProcess, TimeUnit, TypeOfStatisticalProcessing, TypeOfTimeInterval,
};
use super::HorizontalAnalysisForecastTemplate;

pub struct AverageAccumulationExtremeHorizontalAnalysisForecastTemplate {
    data: Vec<u8>,
    discipline: u8,
}

impl Template for AverageAccumulationExtremeHorizontalAnalysisForecastTemplate {
    fn data(&self) -> &[u8] {
        &self.data
    }

    fn template_number(&self) -> u16 {
        8
    }

    fn template_type(&self) -> TemplateType {
        TemplateType::Product
    }

    fn template_name(&self) -> &str {
        "Average, Accumulation and/or Extreme values or
        other Statistically-processed values at a horizontal level or
        in a horizontal layer in a continuous or non-continuous time interval"
    }
}

impl AverageAccumulationExtremeHorizontalAnalysisForecastTemplate {
    pub fn new(data: Vec<u8>, discipline: u8) -> Self {
        Self { data, discipline }
    }

    pub fn category_value(&self) -> u8 {
        self.data[9]
    }

    pub fn parameter_value(&self) -> u8 {
        self.data[10]
    }

    pub fn generating_process(&self) -> GeneratingProcess {
        self.data[11].into()
    }

    pub fn observation_cutoff_hours_after_reference_time(&self) -> u16 {
        read_u16_from_bytes(&self.data, 14).unwrap_or(0)
    }

    pub fn observation_cutoff_minutes_after_cutoff_time(&self) -> u8 {
        self.data[16]
    }

    pub fn forecast_time(&self) -> i32 {
        read_i32_from_bytes(&self.data, 18).unwrap_or(0)
    }

    pub fn first_fixed_surface_scale_factor(&self) -> i8 {
        as_signed!(self.data[23], 8, i8)
    }

    pub fn first_fixed_surface_scaled_value(&self) -> i32 {
        as_signed!(read_u32_from_bytes(&self.data, 24).unwrap_or(0), 32, i32)
    }

    pub fn second_fixed_surface_scale_factor(&self) -> i8 {
        as_signed!(self.data[29], 8, i8)
    }

    pub fn second_fixed_surface_scaled_value(&self) -> i32 {
        as_signed!(read_u32_from_bytes(&self.data, 30).unwrap_or(0), 32, i32)
    }

    /// # Panics
    ///
    /// If the file holds a date that does not exist. Use
    /// [`try_valid_end_date`](Self::try_valid_end_date) for untrusted files.
    pub fn valid_end_date(&self) -> DateTime<Utc> {
        self.try_valid_end_date()
            .expect("end of time interval does not exist")
    }

    /// The end of the time interval, or `None` if the file holds a date that does not
    /// exist.
    pub fn try_valid_end_date(&self) -> Option<DateTime<Utc>> {
        read_datetime_from_bytes(self.data(), 34)
    }

    pub fn number_of_time_ranges(&self) -> u8 {
        read_u8_from_bytes(self.data(), 41).unwrap_or(u8::MAX)
    }

    pub fn number_of_values_missing_from_stats(&self) -> u32 {
        read_u32_from_bytes(self.data(), 42).unwrap_or(0)
    }

    pub fn type_of_time_interval(&self) -> TypeOfTimeInterval {
        read_u8_from_bytes(self.data(), 47)
            .unwrap_or(u8::MAX)
            .into()
    }

    pub fn statistical_process_time_unit(&self) -> TimeUnit {
        read_u8_from_bytes(self.data(), 48)
            .unwrap_or(u8::MAX)
            .into()
    }

    pub fn statistical_process_time_interval(&self) -> u32 {
        read_u32_from_bytes(self.data(), 49).unwrap_or(0)
    }
}

impl ProductTemplate for AverageAccumulationExtremeHorizontalAnalysisForecastTemplate {
    fn discipline(&self) -> u8 {
        self.discipline
    }

    fn category_value(&self) -> u8 {
        self.data[9]
    }

    fn parameter_value(&self) -> u8 {
        self.data[10]
    }

    fn generating_process(&self) -> GeneratingProcess {
        self.data[11].into()
    }

    fn time_unit(&self) -> TimeUnit {
        self.data[17].into()
    }

    fn time_increment_unit(&self) -> Option<TimeUnit> {
        Some(
            read_u8_from_bytes(self.data(), 53)
                .unwrap_or(u8::MAX)
                .into(),
        )
    }

    fn time_interval(&self) -> i32 {
        read_i32_from_bytes(&self.data, 18).unwrap_or(0)
    }

    fn time_increment_interval(&self) -> Option<u32> {
        Some(read_u32_from_bytes(self.data(), 54).unwrap_or(0))
    }

    fn forecast_end_datetime(&self, _reference_date: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.try_valid_end_date()
    }

    fn first_fixed_surface_type(&self) -> FixedSurfaceType {
        self.data[22].into()
    }

    fn first_fixed_surface_value(&self) -> Option<f64> {
        HorizontalAnalysisForecastTemplate::scale_value(
            self.first_fixed_surface_scale_factor(),
            self.first_fixed_surface_scaled_value(),
        )
    }

    fn second_fixed_surface_type(&self) -> FixedSurfaceType {
        self.data[28].into()
    }

    fn second_fixed_surface_value(&self) -> Option<f64> {
        HorizontalAnalysisForecastTemplate::scale_value(
            self.second_fixed_surface_scale_factor(),
            self.second_fixed_surface_scaled_value(),
        )
    }

    fn derived_forecast_type(&self) -> Option<super::tables::DerivedForecastType> {
        None
    }

    fn statistical_process_type(&self) -> Option<TypeOfStatisticalProcessing> {
        Some(
            read_u8_from_bytes(self.data(), 46)
                .unwrap_or(u8::MAX)
                .into(),
        )
    }
}
