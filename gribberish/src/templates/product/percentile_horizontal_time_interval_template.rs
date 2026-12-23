use crate::templates::template::{Template, TemplateType};
use crate::utils::{read_datetime_from_bytes, read_i32_from_bytes, read_u32_from_bytes};
use chrono::prelude::*;

use super::product_template::ProductTemplate;
use super::tables::{FixedSurfaceType, GeneratingProcess, TimeUnit, TypeOfStatisticalProcessing};
use super::HorizontalAnalysisForecastTemplate;

/// Product Definition Template 4.10
/// Percentile forecasts at a horizontal level or in a horizontal layer
/// in a continuous or non-continuous time interval
pub struct PercentileHorizontalTimeIntervalTemplate {
    data: Vec<u8>,
    discipline: u8,
}

impl Template for PercentileHorizontalTimeIntervalTemplate {
    fn data(&self) -> &[u8] {
        &self.data
    }

    fn template_number(&self) -> u16 {
        10
    }

    fn template_type(&self) -> TemplateType {
        TemplateType::Product
    }

    fn template_name(&self) -> &str {
        "Percentile forecasts at a horizontal level or in a horizontal layer in a continuous or non-continuous time interval"
    }
}

impl PercentileHorizontalTimeIntervalTemplate {
    pub fn new(data: Vec<u8>, discipline: u8) -> Self {
        Self { data, discipline }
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

    // Octet 35: percentile value (1-99)
    pub fn percentile_value(&self) -> u8 {
        self.data.get(34).copied().unwrap_or(0)
    }

    // Time interval fields start at octet 36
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
        read_datetime_from_bytes(self.data(), 35)
    }

    pub fn number_of_time_ranges(&self) -> u8 {
        self.data().get(42).copied().unwrap_or(0)
    }

    pub fn number_of_values_missing_from_stats(&self) -> u32 {
        read_u32_from_bytes(self.data(), 43).unwrap_or(0)
    }

    pub fn statistical_process(&self) -> TypeOfStatisticalProcessing {
        self.data().get(47).copied().unwrap_or(255).into()
    }
}

impl ProductTemplate for PercentileHorizontalTimeIntervalTemplate {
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
        self.data().get(54).map(|&v| v.into())
    }

    fn time_interval(&self) -> i32 {
        read_i32_from_bytes(&self.data, 18).unwrap_or(0)
    }

    fn time_increment_interval(&self) -> Option<u32> {
        if self.data().len() > 55 {
            Some(read_u32_from_bytes(self.data(), 55).unwrap_or(0))
        } else {
            None
        }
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
        Some(self.statistical_process())
    }

    fn percentile_value(&self) -> Option<u8> {
        Some(self.data[34])
    }
}
