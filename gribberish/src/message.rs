use crate::error::GribberishError;
use crate::grib1::Grib1Message;
use crate::sections::{indicator::Discipline, section::Section, section::SectionIterator};
use crate::templates::grid_definition::GridDefinitionTemplate;
use crate::templates::product::parameters;
use crate::templates::product::product_template::{ProductTemplate, WavePeriodRange};
use crate::templates::product::tables::{
    DerivedForecastType, FixedSurfaceType, GeneratingProcess, ProbabilityType, TimeUnit,
    TypeOfStatisticalProcessing,
};
use crate::utils::iter::projection::LatLngProjection;
use bitvec::view::BitView;
use chrono::{DateTime, Utc};
use gribberish_types::Parameter;
use std::collections::HashMap;
use std::vec::Vec;

pub fn scan_messages(data: &[u8]) -> HashMap<String, (usize, usize)> {
    let message_iter = MessageIterator::from_data(data, 0);

    message_iter
        .enumerate()
        .map(|(index, m)| match m.key() {
            Ok(var) => (var, (index, m.byte_offset())),
            Err(_) => ("unknown".into(), (index, m.byte_offset())),
        })
        .collect()
}

pub fn read_messages<'a>(data: &'a [u8]) -> MessageIterator<'a> {
    MessageIterator { data, offset: 0 }
}

pub fn read_message<'a>(data: &'a [u8], offset: usize) -> Option<Message<'a>> {
    Message::from_data(data, offset)
}

pub struct MessageIterator<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> MessageIterator<'a> {
    pub fn from_data(data: &'a [u8], offset: usize) -> Self {
        MessageIterator { data, offset }
    }

    pub fn current_offset(&self) -> usize {
        self.offset
    }
}

impl<'a> Iterator for MessageIterator<'a> {
    type Item = Message<'a>;

    fn next(&mut self) -> std::option::Option<<Self as std::iter::Iterator>::Item> {
        // Scan forward to find the next GRIB magic header
        while self.offset + 4 <= self.data.len() {
            if &self.data[self.offset..self.offset + 4] == b"GRIB" {
                // Found a potential GRIB message
                match Message::from_data(self.data, self.offset) {
                    Some(m) => {
                        self.offset += m.len();
                        return Some(m);
                    }
                    None => {
                        // Failed to parse, skip past this "GRIB" and keep scanning
                        self.offset += 1;
                    }
                }
            } else {
                self.offset += 1;
            }
        }
        None
    }
}

pub enum Message<'a> {
    Grib1 {
        data: &'a [u8],
        offset: usize,
        message: Grib1Message,
    },
    Grib2 {
        data: &'a [u8],
        offset: usize,
    },
}

impl<'a> Message<'a> {
    pub fn from_data(data: &'a [u8], offset: usize) -> Option<Message<'a>> {
        // Check if there's enough data for GRIB header
        if offset + 8 > data.len() {
            return None;
        }

        // Check for GRIB magic
        if &data[offset..offset + 4] != b"GRIB" {
            return None;
        }

        // Edition is at byte 7 (0-indexed)
        let edition = data[offset + 7];

        match edition {
            1 => {
                // Parse as GRIB1
                match Grib1Message::from_data(data, offset) {
                    Ok(message) => Some(Message::Grib1 {
                        data,
                        offset,
                        message,
                    }),
                    Err(_) => None,
                }
            }
            2 => {
                // Parse as GRIB2 (existing logic)
                let mut sections = SectionIterator { data, offset };

                match sections.next() {
                    Some(Section::Indicator(_)) => Some(Message::Grib2 { data, offset }),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn byte_data(&self) -> &'a [u8] {
        match self {
            Message::Grib1 { data, .. } => data,
            Message::Grib2 { data, .. } => data,
        }
    }

    pub fn byte_offset(&self) -> usize {
        match self {
            Message::Grib1 { offset, .. } => *offset,
            Message::Grib2 { offset, .. } => *offset,
        }
    }

    pub fn sections(&self) -> SectionIterator<'_> {
        match self {
            Message::Grib1 { data, offset, .. } => SectionIterator {
                data,
                offset: *offset,
            },
            Message::Grib2 { data, offset } => SectionIterator {
                data,
                offset: *offset,
            },
        }
    }

    pub fn key(&self) -> Result<String, GribberishError> {
        let time = self
            .forecast_date()
            .map(|t| format!(":{}", t.format("%Y%m%d%H%M")))
            .unwrap_or("".into())
            .to_string();
        let var = self.variable_abbrev()?;
        let derived_forecast_type = if let Some(dft) = self.derived_forecast_type()? {
            dft.abbv()
        } else {
            "".into()
        };
        let generating_process = self.generating_process()?.to_string();
        let statistical_process = self
            .statistical_process_type()
            .unwrap_or(None)
            .map_or("".to_string(), |s| format!("{s} "));
        let first_fixed_surface = self.first_fixed_surface()?;
        let first_level = if first_fixed_surface.0 == FixedSurfaceType::Missing {
            "".into()
        } else {
            let level_value = if let Some(value) = first_fixed_surface.1 {
                format!("{:.0}", value)
            } else {
                "".into()
            };

            format!(
                ":{level_value} in {}",
                Parameter::from(first_fixed_surface.0).name
            )
        };

        let second_fixed_surface = self.second_fixed_surface()?;
        let second_level = if second_fixed_surface.0 == FixedSurfaceType::Missing {
            "".into()
        } else {
            let level_value = if let Some(value) = second_fixed_surface.1 {
                format!("{:.0}", value)
            } else {
                "".into()
            };

            format!(
                ":{level_value} in {}",
                Parameter::from(second_fixed_surface.0).name
            )
        };

        // Include perturbation number for ensemble members
        let perturbation = self
            .perturbation_number()
            .unwrap_or(None)
            .map_or("".to_string(), |p| format!(":ens{p}"));

        let percentile = self
            .percentile_value()
            .unwrap_or(None)
            .map_or("".to_string(), |p| format!(":pctl{p}"));

        let probability = match self.probability_type().unwrap_or(None) {
            Some(pt) => {
                let lower = self
                    .probability_lower_limit()
                    .unwrap_or(None)
                    .map_or("".to_string(), |v| format!("_{v:.5}"));
                let upper = self
                    .probability_upper_limit()
                    .unwrap_or(None)
                    .map_or("".to_string(), |v| format!("_{v:.5}"));
                format!(":probt{}{lower}{upper}", pt as u8)
            }
            None => "".to_string(),
        };

        let anomaly = if self.is_anomaly().unwrap_or(false) {
            ":anom"
        } else {
            ""
        };

        // Wave period band (templates 4.103/4.104) - distinguishes otherwise identical
        // period-banded significant wave height messages from one another.
        let wave_period = match self.wave_period_range().unwrap_or(None) {
            Some((lower, upper)) => {
                let lower = lower.map_or("".to_string(), |v| format!("{v:.0}"));
                let upper = upper.map_or("".to_string(), |v| format!("{v:.0}"));
                format!(":per{lower}-{upper}s")
            }
            None => "".to_string(),
        };

        Ok(format!(
            "{var}{time}{first_level}{second_level}{perturbation}{percentile}{probability}{wave_period}{anomaly}:{statistical_process}{generating_process}{derived_forecast_type}"
        ))
    }

    pub fn variable_names(messages: Vec<Message>) -> Vec<Option<String>> {
        Message::parameters(messages)
            .iter()
            .map(|p| p.as_ref().map(|p| p.name.clone()))
            .collect()
    }

    pub fn variable_abbrevs(messages: Vec<Message>) -> Vec<Option<String>> {
        Message::parameters(messages)
            .iter()
            .map(|p| p.as_ref().map(|p| p.abbrev.clone()))
            .collect()
    }

    pub fn units(messages: Vec<Message>) -> Vec<Option<String>> {
        Message::parameters(messages)
            .iter()
            .map(|p| p.as_ref().map(|p| p.unit.clone()))
            .collect()
    }

    pub fn parameters(messages: Vec<Message>) -> Vec<Option<Parameter>> {
        messages
            .iter()
            .map(|m| m.parameter())
            .map(|r| r.ok())
            .collect()
    }

    pub fn forecast_dates(messages: Vec<Message>) -> Vec<Option<DateTime<Utc>>> {
        messages
            .iter()
            .map(|m| m.forecast_date())
            .map(|r| r.ok())
            .collect()
    }

    pub fn len(&self) -> usize {
        match self {
            Message::Grib1 { message, .. } => message.length(),
            Message::Grib2 { .. } => match self.sections().next() {
                Some(Section::Indicator(i)) => i.total_length() as usize,
                Some(_) => 0,
                None => 0,
            },
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn section_count(&self) -> usize {
        self.sections().count()
    }

    pub fn discipline(&self) -> Result<Discipline, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(Discipline::Meteorological),
            Message::Grib2 { .. } => match self.sections().next().unwrap() {
                Section::Indicator(indicator) => Ok(indicator.discipline()),
                _ => Err(GribberishError::MessageError(
                    "Indicator section not found when reading discipline".into(),
                )),
            }
            .clone(),
        }
    }

    pub fn product_template_id(&self) -> Result<u16, GribberishError> {
        let mut sections = self.sections();

        let product_definition = unwrap_or_return!(
            sections.find_map(|s| match s {
                Section::ProductDefinition(product_definition) => Some(product_definition),
                _ => None,
            }),
            GribberishError::MessageError(
                "Product definition section not found when reading variable data".into()
            )
        );

        Ok(product_definition.product_definition_template_number())
    }

    pub fn product_template(&self) -> Result<Box<dyn ProductTemplate>, GribberishError> {
        let mut sections = self.sections();

        let discipline = unwrap_or_return!(
            sections.find_map(|s| match s {
                Section::Indicator(indicator) => Some(indicator.discipline_value()),
                _ => None,
            }),
            GribberishError::MessageError(
                "Failed to read discipline value from indicator section".into()
            )
        );

        let product_definition = unwrap_or_return!(
            sections.find_map(|s| match s {
                Section::ProductDefinition(product_definition) => Some(product_definition),
                _ => None,
            }),
            GribberishError::MessageError(
                "Product definition section not found when reading variable data".into()
            )
        );

        let product_template = unwrap_or_return!(
            product_definition.product_definition_template(discipline),
            GribberishError::MessageError(
                "Only HorizontalAnalysisForecast templates are supported at this time".into()
            )
        );

        Ok(product_template)
    }

    pub fn grid_template(&self) -> Result<Box<dyn GridDefinitionTemplate>, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                // For GRIB1, get the grid from the message
                let grid = message.grid().ok_or_else(|| {
                    GribberishError::MessageError(
                        "GRIB1 message missing grid description section".to_string(),
                    )
                })?;
                Ok(Box::new(grid.clone()) as Box<dyn GridDefinitionTemplate>)
            }
            Message::Grib2 { .. } => {
                // For GRIB2, use the existing section-based approach
                let grid_definition = unwrap_or_return!(
                    self.sections().find_map(|s| match s {
                        Section::GridDefinition(grid_definition) => Some(grid_definition),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Grid definition section not found when reading variable data".into()
                    )
                );

                let grid_template = unwrap_or_return!(
                    grid_definition.grid_definition_template(),
                    GribberishError::MessageError(
                        "Only latitude longitude templates supported at this time".into()
                    )
                );

                Ok(grid_template)
            }
        }
    }

    pub fn parameter_index(&self) -> Result<String, GribberishError> {
        let discipline = self.discipline()?;
        let product_template = self.product_template()?;
        let category = product_template.category_value();
        let parameter = product_template.parameter_value();

        Ok(format!("({}, {}, {})", discipline, category, parameter))
    }

    /// Originating centre (WMO Common Code Table C-11), e.g. 7 for NCEP or 98 for ECMWF.
    pub fn originating_centre(&self) -> Result<u16, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => Ok(message.center_id() as u16),
            Message::Grib2 { .. } => Ok(unwrap_or_return!(
                self.sections().find_map(|s| match s {
                    Section::Identification(identification) =>
                        Some(identification.originating_centre()),
                    _ => None,
                }),
                GribberishError::MessageError(
                    "Identification section not found when reading originating centre".into()
                )
            )),
        }
    }

    /// The message's parameter. Local parameter numbers resolve against the
    /// originating centre's table; anything no known table defines comes back as
    /// a placeholder named after its `(discipline, category, number)`.
    pub fn parameter(&self) -> Result<Parameter, GribberishError> {
        let centre = self.originating_centre()?;
        let discipline = self.discipline_value()?;
        let product_template = self.product_template()?;
        let category = product_template.category_value();
        let number = product_template.parameter_value();

        Ok(parameters::parameter(centre, discipline, category, number)
            .unwrap_or_else(|| parameters::unknown_parameter(discipline, category, number)))
    }

    pub fn category(&self) -> Result<String, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok("unknown".to_string()),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(parameters::category(
                    self.originating_centre()?,
                    self.discipline_value()?,
                    product_template.category_value(),
                )
                .to_owned())
            }
        }
    }

    pub fn discipline_value(&self) -> Result<u8, GribberishError> {
        let discipline = self.discipline()?;
        Ok(discipline as u8)
    }

    pub fn category_value(&self) -> Result<u8, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(255),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.category_value())
            }
        }
    }

    pub fn parameter_value(&self) -> Result<u8, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(255),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.parameter_value())
            }
        }
    }

    pub fn variable_name(&self) -> Result<String, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (_, name, _) = message.parameter().ok_or_else(|| {
                    GribberishError::MessageError("Parameter not found".to_string())
                })?;
                Ok(name)
            }
            Message::Grib2 { .. } => {
                let parameter = self.parameter()?;
                Ok(parameter.name)
            }
        }
    }

    pub fn variable_abbrev(&self) -> Result<String, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (abbrev, _, _) = message.parameter().ok_or_else(|| {
                    GribberishError::MessageError("Parameter not found".to_string())
                })?;
                Ok(abbrev)
            }
            Message::Grib2 { .. } => {
                let parameter = self.parameter()?;
                Ok(parameter.abbrev)
            }
        }
    }

    pub fn unit(&self) -> Result<String, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (_, _, unit) = message.parameter().ok_or_else(|| {
                    GribberishError::MessageError("Parameter not found".to_string())
                })?;
                Ok(unit)
            }
            Message::Grib2 { .. } => {
                // Probability products (templates 4.5 and 4.9) carry the
                // parameter the threshold applies to, but their values are
                // percentages rather than that parameter's unit.
                if self.probability_type()?.is_some() {
                    return Ok("%".to_string());
                }
                let parameter = self.parameter()?;
                Ok(parameter.unit)
            }
        }
    }

    pub fn reference_date(&self) -> Result<DateTime<Utc>, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => message
                .reference_datetime()
                .map_err(GribberishError::MessageError),
            Message::Grib2 { .. } => {
                let reference_date = unwrap_or_return!(
                    self.sections().find_map(|s| match s {
                        Section::Identification(identification) =>
                            Some(identification.reference_date()),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Identification section not found when reading reference date".into()
                    )
                );
                Ok(reference_date)
            }
        }
    }

    pub fn generating_process(&self) -> Result<GeneratingProcess, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(GeneratingProcess::Forecast),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.generating_process())
            }
        }
    }

    pub fn derived_forecast_type(&self) -> Result<Option<DerivedForecastType>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.derived_forecast_type())
            }
        }
    }

    pub fn is_anomaly(&self) -> Result<bool, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(false),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.is_anomaly())
            }
        }
    }

    pub fn perturbation_number(&self) -> Result<Option<u8>, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => Ok(message.ensemble_number()),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.perturbation_number())
            }
        }
    }

    pub fn number_of_ensemble_members(&self) -> Result<Option<u8>, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => Ok(message.number_of_ensemble_members()),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.number_of_ensemble_members())
            }
        }
    }

    pub fn statistical_process_type(
        &self,
    ) -> Result<Option<TypeOfStatisticalProcessing>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.statistical_process_type())
            }
        }
    }

    pub fn percentile_value(&self) -> Result<Option<u8>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.percentile_value())
            }
        }
    }

    /// Returns the inclusive wave period range `(lower, upper)` in seconds for
    /// messages that select waves by period band (templates 4.103 and 4.104). Returns
    /// `None` for any other product template.
    pub fn wave_period_range(&self) -> Result<Option<WavePeriodRange>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.wave_period_range())
            }
        }
    }

    pub fn probability_type(&self) -> Result<Option<ProbabilityType>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.probability_type())
            }
        }
    }

    pub fn forecast_probability_number(&self) -> Result<Option<u8>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.forecast_probability_number())
            }
        }
    }

    pub fn probability_lower_limit(&self) -> Result<Option<f64>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.probability_lower_limit())
            }
        }
    }

    pub fn probability_upper_limit(&self) -> Result<Option<f64>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.probability_upper_limit())
            }
        }
    }

    pub fn forecast_date(&self) -> Result<DateTime<Utc>, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => message
                .forecast_datetime()
                .map_err(GribberishError::MessageError),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                let reference_date = self.reference_date()?;
                Ok(product_template.forecast_datetime(reference_date))
            }
        }
    }

    pub fn forecast_end_date(&self) -> Result<Option<DateTime<Utc>>, GribberishError> {
        match self {
            Message::Grib1 { .. } => {
                // GRIB1 messages don't have a separate forecast end date
                // They only have a single forecast time
                Ok(None)
            }
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                let reference_date = self.reference_date()?;
                Ok(product_template.forecast_end_datetime(reference_date))
            }
        }
    }

    pub fn time_unit(&self) -> Result<TimeUnit, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(TimeUnit::Hour),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.time_unit())
            }
        }
    }

    pub fn time_increment_unit(&self) -> Result<Option<TimeUnit>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.time_increment_unit())
            }
        }
    }

    pub fn time_interval(&self) -> Result<i32, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(0),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.time_interval())
            }
        }
    }

    pub fn time_increment_interval(&self) -> Result<Option<u32>, GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok(None),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                Ok(product_template.time_increment_interval())
            }
        }
    }

    pub fn first_fixed_surface(&self) -> Result<(FixedSurfaceType, Option<f64>), GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (level_type_name, level_value, _) = message.level_info();

                // Map GRIB1 level types to GRIB2 FixedSurfaceType
                let fixed_surface_type = match level_type_name.as_str() {
                    "surface" => FixedSurfaceType::GroundOrWater,
                    "isobaric" => FixedSurfaceType::IsobaricSurface,
                    "fixed_height" => FixedSurfaceType::SpecificAltitudeAboveMeanSeaLevel,
                    "fixed_height_above_ground" => {
                        FixedSurfaceType::SpecifiedHeightLevelAboveGround
                    }
                    "mean_sea_level" => FixedSurfaceType::MeanSeaLevel,
                    "sigma" => FixedSurfaceType::SigmaLevel,
                    "hybrid" => FixedSurfaceType::HybridLevel,
                    "depth_below_surface" => FixedSurfaceType::DepthBelowLandSurface,
                    "layer_between_depths" => FixedSurfaceType::DepthBelowLandSurface,
                    "isotherm_zero" => FixedSurfaceType::ZeroDegreeIsotherm,
                    "cloud_base" => FixedSurfaceType::CloudBase,
                    "cloud_top" => FixedSurfaceType::CloudTop,
                    "entire_atmosphere" => FixedSurfaceType::EntireAtmosphere,
                    _ => FixedSurfaceType::Missing,
                };

                let first_fixed_surface_value = if level_value > 0.0 {
                    Some(level_value)
                } else {
                    None
                };

                Ok((fixed_surface_type, first_fixed_surface_value))
            }
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                let surface_type = product_template.first_fixed_surface_type();
                let surface_value = product_template.first_fixed_surface_value();
                Ok((surface_type, surface_value))
            }
        }
    }

    pub fn second_fixed_surface(&self) -> Result<(FixedSurfaceType, Option<f64>), GribberishError> {
        match self {
            Message::Grib1 { .. } => Ok((FixedSurfaceType::Missing, None)),
            Message::Grib2 { .. } => {
                let product_template = self.product_template()?;
                let surface_type = product_template.second_fixed_surface_type();
                let surface_value = product_template.second_fixed_surface_value();
                Ok((surface_type, surface_value))
            }
        }
    }

    pub fn proj_string(&self) -> Result<String, GribberishError> {
        let grid_template = self.grid_template()?;
        Ok(grid_template.proj_string())
    }

    pub fn grid_template_id(&self) -> Result<u16, GribberishError> {
        let grid_definition = unwrap_or_return!(
            self.sections().find_map(|s| match s {
                Section::GridDefinition(grid_definition) => Some(grid_definition),
                _ => None,
            }),
            GribberishError::MessageError(
                "Grid definition section not found when reading variable data".into()
            )
        );

        Ok(grid_definition.grid_definition_template_number())
    }

    pub fn is_regular_grid(&self) -> Result<bool, GribberishError> {
        let grid_template = self.grid_template()?;
        Ok(grid_template.is_regular_grid())
    }

    pub fn crs(&self) -> Result<String, GribberishError> {
        let grid_template = self.grid_template()?;
        Ok(grid_template.crs())
    }

    pub fn grid_dimensions(&self) -> Result<(usize, usize), GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (ni, nj) = message.grid_shape();
                Ok((nj, ni)) // Note: GRIB1 returns (ni, nj) but we need (y, x)
            }
            Message::Grib2 { .. } => {
                let grid_template = self.grid_template()?;
                Ok((grid_template.y_count(), grid_template.x_count()))
            }
        }
    }

    pub fn latlng_projector(&self) -> Result<LatLngProjection, GribberishError> {
        let grid_template = self.grid_template()?;
        grid_template.projector()
    }

    pub fn data_template_number(&self) -> Result<u16, GribberishError> {
        let data_representation = unwrap_or_return!(
            self.sections().find_map(|s| match s {
                Section::DataRepresentation(data_representation) => Some(data_representation),
                _ => None,
            }),
            GribberishError::MessageError(
                "Product definition section not found when reading variable data".into()
            )
        );

        Ok(data_representation.data_representation_template_number())
    }

    pub fn data_compression_type(&self) -> Result<String, GribberishError> {
        let data_representation = unwrap_or_return!(
            self.sections().find_map(|s| match s {
                Section::DataRepresentation(data_representation) => Some(data_representation),
                _ => None,
            }),
            GribberishError::MessageError(
                "Product definition section not found when reading variable data".into()
            )
        );

        let data_representation_template = unwrap_or_return!(
            data_representation.data_representation_template(),
            GribberishError::MessageError(
                "Failed to unpack the data representation template".into()
            )
        );

        Ok(data_representation_template.compression_type())
    }

    pub fn data_point_count(&self) -> Result<usize, GribberishError> {
        let data_representation = unwrap_or_return!(
            self.sections().find_map(|s| match s {
                Section::DataRepresentation(data_representation) => Some(data_representation),
                _ => None,
            }),
            GribberishError::MessageError(
                "Product definition section not found when reading variable data".into()
            )
        );

        Ok(data_representation.data_point_count())
    }

    pub fn has_bitmap(&self) -> bool {
        let bitmap_section = self.sections().find_map(|s| match s {
            Section::Bitmap(bitmap_section) => Some(bitmap_section),
            _ => None,
        });

        match bitmap_section {
            Some(b) => b.has_bitmap(),
            None => false,
        }
    }

    pub fn data(&self) -> Result<Vec<f64>, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => message.data().map_err(GribberishError::MessageError),
            Message::Grib2 { .. } => {
                let data_section = unwrap_or_return!(
                    self.sections().find_map(|s| match s {
                        Section::Data(data_section) => Some(data_section),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Data section not found when reading message data".into()
                    )
                );

                let raw_packed_data = data_section.raw_data_array().view_bits();

                let data_representation_section = unwrap_or_return!(
                    self.sections().find_map(|s| match s {
                        Section::DataRepresentation(data_representation_section) =>
                            Some(data_representation_section),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Data representation section not found when reading message data".into()
                    )
                );

                let data_representation_template = unwrap_or_return!(
                    data_representation_section.data_representation_template(),
                    GribberishError::MessageError(
                        "Failed to unpack the data representation template".into()
                    )
                );

                let scaled_unpacked_data = data_representation_template.unpack(raw_packed_data)?;

                let bitmap_section = unwrap_or_return!(
                    self.sections().find_map(|s| match s {
                        Section::Bitmap(bitmap_section) => Some(bitmap_section),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Bitmap section not found when reading message data".into()
                    )
                );

                let mut data = if bitmap_section.has_bitmap() {
                    bitmap_section.map_data(scaled_unpacked_data)
                } else {
                    scaled_unpacked_data
                };

                let grid_definition = unwrap_or_return!(
                    self.sections().find_map(|s| match s {
                        Section::GridDefinition(grid_definition) => Some(grid_definition),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Grid definition section not found when reading message data".into()
                    )
                );
                data.resize(grid_definition.data_point_count(), 0.0);

                // The coordinates go the same way in every row, so turn round the rows that
                // are stored in the opposite direction.
                if let Some(row_length) = grid_definition.alternating_row_length() {
                    for row in data.chunks_exact_mut(row_length).skip(1).step_by(2) {
                        row.reverse();
                    }
                }

                Ok(data)
            }
        }
    }
}
