use super::grib_section::GribSection;
use crate::{
    templates::product::{
        derived_ensemble_forecast_time_interval_reference_template::DerivedEnsembleForecastTimeIntervalReferenceTemplate,
        derived_ensemble_horizontal_forecast_time_interval_template::DerivedEnsembleHorizontalForecastTimeIntervalTemplate,
        product_template::ProductTemplate,
        AverageAccumulationExtremeHorizontalAnalysisForecastTemplate,
        DerivedEnsembleHorizontalAnalysisForecastTemplate, EnsembleForecastTimeIntervalTemplate,
        HorizontalAnalysisForecastTemplate, HorizontalEnsembleForecastTemplate,
        PercentileHorizontalTemplate, PercentileHorizontalTimeIntervalTemplate,
        ProbabilityHorizontalForecastTemplate, ProbabilityHorizontalTimeIntervalTemplate,
        WavePeriodRangeEnsembleForecastTemplate, WavePeriodRangeHorizontalForecastTemplate,
    },
    utils::{read_u16_from_bytes, read_u32_from_bytes, read_u8_from_bytes},
};

pub struct ProductDefinitionSection<'a> {
    data: &'a [u8],
}

impl<'a> ProductDefinitionSection<'a> {
    pub fn from_data(data: &'a [u8]) -> Self {
        ProductDefinitionSection { data }
    }

    pub fn coord_values_after_template(&self) -> u16 {
        read_u16_from_bytes(self.data, 5).unwrap_or(0)
    }

    pub fn product_definition_template_number(&self) -> u16 {
        read_u16_from_bytes(self.data, 7).unwrap_or(0)
    }

    pub fn product_definition_template(&self, discipline: u8) -> Option<Box<dyn ProductTemplate>> {
        let template_number = self.product_definition_template_number();
        // The templates read their fields at fixed offsets. For those covering a time
        // interval this is the part before the list of time ranges, which may be empty.
        let minimum_length = match template_number {
            0 => 34,
            1 => 37,
            2 => 36,
            5 => 47,
            6 => 35,
            8 => 46,
            9 => 59,
            10 => 47,
            11 => 49,
            12 => 48,
            103 => 45,
            104 => 48,
            107 => 60,
            _ => return None,
        };
        if self.data.len() < minimum_length {
            return None;
        }

        match template_number {
            0 => Some(Box::new(HorizontalAnalysisForecastTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            1 => Some(Box::new(HorizontalEnsembleForecastTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            2 => Some(Box::new(
                DerivedEnsembleHorizontalAnalysisForecastTemplate::new(
                    self.data.to_vec(),
                    discipline,
                ),
            )),
            8 => Some(Box::new(
                AverageAccumulationExtremeHorizontalAnalysisForecastTemplate::new(
                    self.data.to_vec(),
                    discipline,
                ),
            )),
            5 => Some(Box::new(ProbabilityHorizontalForecastTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            6 => Some(Box::new(PercentileHorizontalTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            9 => Some(Box::new(ProbabilityHorizontalTimeIntervalTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            10 => Some(Box::new(PercentileHorizontalTimeIntervalTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            11 => Some(Box::new(EnsembleForecastTimeIntervalTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            12 => Some(Box::new(
                DerivedEnsembleHorizontalForecastTimeIntervalTemplate::new(
                    self.data.to_vec(),
                    discipline,
                ),
            )),
            103 => Some(Box::new(WavePeriodRangeHorizontalForecastTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            104 => Some(Box::new(WavePeriodRangeEnsembleForecastTemplate::new(
                self.data.to_vec(),
                discipline,
            ))),
            107 => Some(Box::new(
                DerivedEnsembleForecastTimeIntervalReferenceTemplate::new(
                    self.data.to_vec(),
                    discipline,
                ),
            )),
            _ => None,
        }
    }
}

impl<'a> GribSection for ProductDefinitionSection<'a> {
    fn len(&self) -> usize {
        read_u32_from_bytes(self.data, 0).unwrap_or(0) as usize
    }

    fn number(&self) -> u8 {
        read_u8_from_bytes(self.data, 4).unwrap_or(0)
    }
}
