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
use chrono::{DateTime, Datelike, Timelike, Utc};
use gribberish_types::Parameter;
use std::collections::HashMap;
use std::fmt::Write;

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
        while let Some(rest) = self.data.get(self.offset..).filter(|r| r.len() >= 4) {
            if rest.starts_with(b"GRIB") {
                // Found a potential GRIB message
                if let Some(message) = Message::from_data(self.data, self.offset) {
                    // A message is never shorter than its header, so this always
                    // moves forward.
                    self.offset = self.offset.saturating_add(message.len());
                    return Some(message);
                }
            }
            // Not a message: move past this byte and keep scanning
            self.offset += 1;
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
        let message = data.get(offset..)?;
        if !message.starts_with(b"GRIB") {
            return None;
        }

        // Edition is at byte 7 (0-indexed)
        match message.get(7)? {
            1 => {
                // Parse as GRIB1
                let message = Grib1Message::from_data(data, offset).ok()?;
                Some(Message::Grib1 {
                    data,
                    offset,
                    message,
                })
            }
            2 => {
                // The sections are parsed on demand, but the message must at least be as
                // long as its own header.
                match Section::from_data(data, offset)? {
                    Section::Indicator(indicator) if indicator.total_length() >= 16 => {
                        Some(Message::Grib2 { data, offset })
                    }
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

    /// The sections of this message, and no further: a section missing from it is not
    /// picked up from the message after.
    pub fn sections(&self) -> SectionIterator<'_> {
        let (data, offset) = (self.byte_data(), self.byte_offset());
        let end = offset.saturating_add(self.len()).min(data.len());
        SectionIterator {
            data: &data[..end],
            offset,
        }
    }

    pub fn key(&self) -> Result<String, GribberishError> {
        Ok(self.describe()?.key())
    }

    /// Everything the product definition says about this message. Parsing it once is much
    /// cheaper than going through the individual accessors.
    pub(crate) fn describe(&self) -> Result<Description, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (abbrev, name, unit) = message.parameter().ok_or_else(|| {
                    GribberishError::MessageError("Parameter not found".to_string())
                })?;
                Ok(Description {
                    parameter: Parameter { name, unit, abbrev },
                    discipline: self.discipline()?,
                    category: self.category()?,
                    category_value: self.category_value()?,
                    parameter_value: self.parameter_value()?,
                    generating_process: self.generating_process()?,
                    statistical_process: self.statistical_process_type()?,
                    derived_forecast_type: self.derived_forecast_type()?,
                    reference_date: self.reference_date(),
                    forecast_date: self.forecast_date(),
                    forecast_end_date: self.forecast_end_date()?,
                    time_unit: self.time_unit()?,
                    time_increment_unit: self.time_increment_unit()?,
                    time_interval: self.time_interval()?,
                    time_increment_interval: self.time_increment_interval()?,
                    first_fixed_surface: self.first_fixed_surface()?,
                    second_fixed_surface: self.second_fixed_surface()?,
                    perturbation_number: self.perturbation_number()?,
                    number_of_ensemble_members: self.number_of_ensemble_members()?,
                    percentile_value: self.percentile_value()?,
                    probability_type: self.probability_type()?,
                    forecast_probability_number: self.forecast_probability_number()?,
                    probability_lower_limit: self.probability_lower_limit()?,
                    probability_upper_limit: self.probability_upper_limit()?,
                    is_anomaly: self.is_anomaly()?,
                    wave_period_range: self.wave_period_range()?,
                })
            }
            Message::Grib2 { .. } => {
                let product = self.product_template()?;
                let centre = self.originating_centre()?;
                let discipline = self.discipline()?;
                let reference_date = self.reference_date();
                let category_value = product.category_value();
                let parameter_value = product.parameter_value();
                let probability_type = product.probability_type();
                let mut parameter = resolve_parameter(
                    centre,
                    discipline.clone() as u8,
                    category_value,
                    parameter_value,
                );
                if probability_type.is_some() {
                    parameter.unit = PROBABILITY_UNIT.to_string();
                }
                Ok(Description {
                    parameter,
                    category: parameters::category(
                        centre,
                        discipline.clone() as u8,
                        category_value,
                    )
                    .to_owned(),
                    discipline,
                    category_value,
                    parameter_value,
                    generating_process: product.generating_process(),
                    statistical_process: product.statistical_process_type(),
                    derived_forecast_type: product.derived_forecast_type(),
                    forecast_date: reference_date
                        .clone()
                        .map(|date| product.forecast_datetime(date)),
                    forecast_end_date: reference_date
                        .as_ref()
                        .ok()
                        .and_then(|&date| product.forecast_end_datetime(date)),
                    reference_date,
                    time_unit: product.time_unit(),
                    time_increment_unit: product.time_increment_unit(),
                    time_interval: product.time_interval(),
                    time_increment_interval: product.time_increment_interval(),
                    first_fixed_surface: (
                        product.first_fixed_surface_type(),
                        product.first_fixed_surface_value(),
                    ),
                    second_fixed_surface: (
                        product.second_fixed_surface_type(),
                        product.second_fixed_surface_value(),
                    ),
                    perturbation_number: product.perturbation_number(),
                    number_of_ensemble_members: product.number_of_ensemble_members(),
                    percentile_value: product.percentile_value(),
                    probability_type,
                    forecast_probability_number: product.forecast_probability_number(),
                    probability_lower_limit: product.probability_lower_limit(),
                    probability_upper_limit: product.probability_upper_limit(),
                    is_anomaly: product.is_anomaly(),
                    wave_period_range: product.wave_period_range(),
                })
            }
        }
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
            Message::Grib2 { data, offset } => match Section::from_data(data, *offset) {
                Some(Section::Indicator(i)) => {
                    usize::try_from(i.total_length()).unwrap_or(usize::MAX)
                }
                _ => 0,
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
            Message::Grib2 { .. } => match self.sections().next() {
                Some(Section::Indicator(indicator)) => Ok(indicator.discipline()),
                _ => Err(GribberishError::MessageError(
                    "Indicator section not found when reading discipline".into(),
                )),
            },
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

        Ok(resolve_parameter(centre, discipline, category, number))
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
                if self.probability_type()?.is_some() {
                    return Ok(PROBABILITY_UNIT.to_string());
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
                            Some(identification.try_reference_date()),
                        _ => None,
                    }),
                    GribberishError::MessageError(
                        "Identification section not found when reading reference date".into()
                    )
                );
                reference_date.ok_or_else(|| {
                    GribberishError::MessageError("Reference date does not exist".into())
                })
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

    /// How many values [`data`](Self::data) returns, including missing ones. A message
    /// of a few hundred bytes can claim billions, so check this before decoding data from
    /// an untrusted source whose size is known.
    pub fn grid_point_count(&self) -> Result<usize, GribberishError> {
        match self {
            Message::Grib1 { message, .. } => {
                let (ni, nj) = message.grid_shape();
                Ok(ni.saturating_mul(nj))
            }
            Message::Grib2 { .. } => self
                .sections()
                .find_map(|s| match s {
                    Section::GridDefinition(grid) => Some(grid.data_point_count()),
                    _ => None,
                })
                .ok_or_else(|| {
                    GribberishError::MessageError("Grid definition section not found".into())
                }),
        }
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

    /// Decode the message's values, one for each grid point, with NaN for missing ones.
    ///
    /// A message whose payload holds fewer values than its grid has points is an error.
    pub fn data(&self) -> Result<Vec<f64>, GribberishError> {
        let missing_section = |name: &str| {
            GribberishError::MessageError(format!(
                "{name} section not found when reading message data"
            ))
        };

        if let Message::Grib1 { message, .. } = self {
            return message.data().map_err(GribberishError::MessageError);
        }

        // The first section of each kind describes the message.
        let (mut grid, mut representation, mut bitmap, mut packed) = (None, None, None, None);
        for section in self.sections() {
            match section {
                Section::GridDefinition(s) if grid.is_none() => grid = Some(s),
                Section::DataRepresentation(s) if representation.is_none() => {
                    representation = Some(s)
                }
                Section::Bitmap(s) if bitmap.is_none() => bitmap = Some(s),
                Section::Data(s) if packed.is_none() => packed = Some(s),
                _ => {}
            }
        }
        let packed = packed.ok_or_else(|| missing_section("Data"))?;
        let representation =
            representation.ok_or_else(|| missing_section("Data representation"))?;
        let bitmap = bitmap.ok_or_else(|| missing_section("Bitmap"))?;
        let points = grid
            .ok_or_else(|| missing_section("Grid definition"))?
            .data_point_count();

        // Checked before decoding, so that the number of points can be trusted to be in
        // proportion to the size of the message when there is a bitmap.
        if bitmap.has_bitmap() && bitmap.raw_bitmap_data().len() < points.div_ceil(8) {
            return Err(GribberishError::MessageError(format!(
                "Bitmap is too short for {points} grid points"
            )));
        }

        let template = representation
            .data_representation_template()
            .ok_or_else(|| {
                GribberishError::MessageError(
                    "Failed to unpack the data representation template".into(),
                )
            })?;
        let mut values = template.unpack_bytes(packed.raw_data_array(), points)?;

        if bitmap.has_bitmap() {
            return Ok(bitmap.map_points(values, points));
        }
        if values.len() < points {
            return Err(GribberishError::MessageError(format!(
                "Data section holds {} values for {points} grid points",
                values.len()
            )));
        }
        values.truncate(points);
        Ok(values)
    }
}

/// Probability products (templates 4.5 and 4.9) carry the parameter the threshold applies
/// to, but their values are percentages rather than that parameter's unit.
const PROBABILITY_UNIT: &str = "%";

fn resolve_parameter(centre: u16, discipline: u8, category: u8, number: u8) -> Parameter {
    parameters::parameter(centre, discipline, category, number)
        .unwrap_or_else(|| parameters::unknown_parameter(discipline, category, number))
}

/// What a message's product definition says about it. See [`Message::describe`].
pub(crate) struct Description {
    pub parameter: Parameter,
    pub discipline: Discipline,
    pub category: String,
    pub category_value: u8,
    pub parameter_value: u8,
    pub generating_process: GeneratingProcess,
    pub statistical_process: Option<TypeOfStatisticalProcessing>,
    pub derived_forecast_type: Option<DerivedForecastType>,
    pub reference_date: Result<DateTime<Utc>, GribberishError>,
    pub forecast_date: Result<DateTime<Utc>, GribberishError>,
    pub forecast_end_date: Option<DateTime<Utc>>,
    pub time_unit: TimeUnit,
    pub time_increment_unit: Option<TimeUnit>,
    pub time_interval: i32,
    pub time_increment_interval: Option<u32>,
    pub first_fixed_surface: (FixedSurfaceType, Option<f64>),
    pub second_fixed_surface: (FixedSurfaceType, Option<f64>),
    pub perturbation_number: Option<u8>,
    pub number_of_ensemble_members: Option<u8>,
    pub percentile_value: Option<u8>,
    pub probability_type: Option<ProbabilityType>,
    pub forecast_probability_number: Option<u8>,
    pub probability_lower_limit: Option<f64>,
    pub probability_upper_limit: Option<f64>,
    pub is_anomaly: bool,
    pub wave_period_range: Option<WavePeriodRange>,
}

impl Description {
    /// A string that tells the messages of a file apart.
    pub fn key(&self) -> String {
        // Writing to a `String` cannot fail.
        self.write_key().unwrap_or_default()
    }

    fn write_key(&self) -> Result<String, std::fmt::Error> {
        let mut key = String::with_capacity(96);
        key.push_str(&self.parameter.abbrev);
        if let Ok(date) = &self.forecast_date {
            write!(
                key,
                ":{:04}{:02}{:02}{:02}{:02}",
                date.year(),
                date.month(),
                date.day(),
                date.hour(),
                date.minute()
            )?;
        }
        for (surface, value) in [&self.first_fixed_surface, &self.second_fixed_surface] {
            if *surface == FixedSurfaceType::Missing {
                continue;
            }
            key.push(':');
            if let Some(value) = value {
                write!(key, "{value:.0}")?;
            }
            write!(key, " in {}", surface.name())?;
        }
        // Include perturbation number for ensemble members
        if let Some(number) = self.perturbation_number {
            write!(key, ":ens{number}")?;
        }
        if let Some(percentile) = self.percentile_value {
            write!(key, ":pctl{percentile}")?;
        }
        if let Some(probability_type) = &self.probability_type {
            write!(key, ":probt{}", probability_type.clone() as u8)?;
            for limit in [self.probability_lower_limit, self.probability_upper_limit]
                .into_iter()
                .flatten()
            {
                write!(key, "_{limit:.5}")?;
            }
        }
        // Wave period band (templates 4.103/4.104) - distinguishes otherwise identical
        // period-banded significant wave height messages from one another.
        if let Some((lower, upper)) = self.wave_period_range {
            key.push_str(":per");
            if let Some(lower) = lower {
                write!(key, "{lower:.0}")?;
            }
            key.push('-');
            if let Some(upper) = upper {
                write!(key, "{upper:.0}")?;
            }
            key.push('s');
        }
        if self.is_anomaly {
            key.push_str(":anom");
        }
        key.push(':');
        if let Some(statistical_process) = &self.statistical_process {
            write!(key, "{statistical_process} ")?;
        }
        write!(key, "{}", self.generating_process)?;
        if let Some(derived_forecast_type) = &self.derived_forecast_type {
            key.push_str(&derived_forecast_type.abbv());
        }
        Ok(key)
    }
}
