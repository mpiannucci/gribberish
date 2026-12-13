//! NCEP local GRIB2 parameters.
//!
//! Numbers 192-254 within WMO categories, and categories 192-254 within WMO
//! disciplines, are reserved for local use; these are NCEP's definitions. Every
//! NOAA centre in [`super::NOAA_CENTRES`] uses them, along with the NSSL MRMS
//! local discipline 209.
//!
//! Reference: https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/
use gribberish_macros::{DisplayDescription, FromValue, ToParameter};
use gribberish_types::Parameter;

use super::mrms::{multiradar_category, multiradar_parameter};

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepTemperatureProduct {
    #[description = "wet bulb globe temperature"]
    #[abbrev = "WETGLBT"]
    #[unit = "K"]
    WetBulbGlobeTemperature = 206,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepMoistureProduct {
    #[description = "categorical rain (NCEP)"]
    #[abbrev = "CRAIN"]
    #[unit = "BOOL"]
    CategoricalRainNcep = 192,
    #[description = "categorical freezing rain (NCEP)"]
    #[abbrev = "CFRZR"]
    #[unit = "BOOL"]
    CategoricalFreezingRainNcep = 193,
    #[description = "categorical ice pellets (NCEP)"]
    #[abbrev = "CICEP"]
    #[unit = "BOOL"]
    CategoricalIcePelletsNcep = 194,
    #[description = "categorical snow (NCEP)"]
    #[abbrev = "CSNOW"]
    #[unit = "BOOL"]
    CategoricalSnowNcep = 195,
    #[description = "convective precipitation rate (NCEP)"]
    #[abbrev = "CPRAT"]
    #[unit = "kgm-2s-1"]
    ConvectivePrecipitationRateNcep = 196,
    #[description = "potential evaporation rate"]
    #[abbrev = "PEVPR"]
    #[unit = "Wm-2"]
    PotentialEvaporationRate = 200,
    #[description = "snow cover (NCEP)"]
    #[abbrev = "SNOWC"]
    #[unit = "%"]
    SnowCoverNcep = 201,
    #[description = "total icing potential diagnostic"]
    #[abbrev = "TIPD"]
    #[unit = "nondim"]
    TotalIcingPotentialDiagnostic = 206,
    #[description = "liquid precipitation (rainfall)"]
    #[abbrev = "ARAIN"]
    #[unit = "kgm-2"]
    LiquidPrecipitationRainfall = 221,
    #[description = "relative humidity with respect to precipitable water"]
    #[abbrev = "RHPW"]
    #[unit = "%"]
    RelativeHumidityPrecipitableWater = 242,
    #[description = "freezing rain"]
    #[abbrev = "FRZR"]
    #[unit = "kgm-2"]
    FreezingRain = 225,
    #[description = "frozen rain"]
    #[abbrev = "FROZR"]
    #[unit = "kgm-2"]
    FrozenRain = 227,
    #[description = "snow to liquid ratio"]
    #[abbrev = "SNLR"]
    #[unit = "kgkg-1"]
    SnowToLiquidRatio = 233,
    #[description = "predominant weather"]
    #[abbrev = "PWTHER"]
    #[unit = "numeric"]
    PredominantWeather = 226,
    #[description = "flat ice accumulation (FRAM)"]
    #[abbrev = "FICEAC"]
    #[unit = "kgm-2"]
    FlatIceAccumulation = 228,
    #[description = "precipitation duration"]
    #[abbrev = "PCPDUR"]
    #[unit = "h"]
    PrecipitationDuration = 234,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepMomentumProduct {
    #[description = "vertical speed shear (NCEP)"]
    #[abbrev = "VWSH"]
    #[unit = "s-1"]
    VerticalSpeedShearNcep = 192,
    #[description = "u-component of storm motion (NCEP)"]
    #[abbrev = "USTM"]
    #[unit = "ms-1"]
    UComponentStormMotionNcep = 194,
    #[description = "v-component of storm motion (NCEP)"]
    #[abbrev = "VSTM"]
    #[unit = "ms-1"]
    VComponentStormMotionNcep = 195,
    #[description = "frictional velocity (NCEP)"]
    #[abbrev = "FRICV"]
    #[unit = "ms-1"]
    FrictionalVelocityNcep = 197,
    #[description = "hourly maximum of upward vertical velocity"]
    #[abbrev = "MAXUVV"]
    #[unit = "ms-1"]
    HourlyMaxUpwardVerticalVelocity = 220,
    #[description = "hourly maximum of downward vertical velocity"]
    #[abbrev = "MAXDVV"]
    #[unit = "ms-1"]
    HourlyMaxDownwardVerticalVelocity = 221,
    #[description = "u component of hourly maximum 10m wind speed"]
    #[abbrev = "MAXUW"]
    #[unit = "ms-1"]
    UComponentHourlyMaximumWindSpeed = 222,
    #[description = "v component of hourly maximum 10m wind speed"]
    #[abbrev = "MAXVW"]
    #[unit = "ms-1"]
    VComponentHourlyMaximumWindSpeed = 223,
    #[description = "ventilation rate"]
    #[abbrev = "VRATE"]
    #[unit = "m2s-1"]
    VentilationRate = 224,
    #[description = "transport wind speed"]
    #[abbrev = "TRWSPD"]
    #[unit = "ms-1"]
    TransportWindSpeed = 225,
    #[description = "transport wind direction"]
    #[abbrev = "TRWDIR"]
    #[unit = "degrees"]
    TransportWindDirection = 226,
    #[description = "tropical wind direction"]
    #[abbrev = "TPWDIR"]
    #[unit = "degrees"]
    TropicalWindDirection = 231,
    #[description = "tropical wind speed"]
    #[abbrev = "TPWSPD"]
    #[unit = "ms-1"]
    TropicalWindSpeed = 232,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepCloudProduct {
    #[description = "sunshine duration"]
    #[abbrev = "SUNSD"]
    #[unit = "s"]
    SunshineDuration = 201,
    #[description = "cloud work function"]
    #[abbrev = "CWORK"]
    #[unit = "Jkg-1"]
    CloudWorkFunction = 193,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepShortWaveRadiationProduct {
    #[description = "downward short wave radiation flux"]
    #[abbrev = "dswrf"]
    #[unit = "Wm-2"]
    DownwardShortWaveRadiationFlux = 192,
    #[description = "upward short wave radiation flux"]
    #[abbrev = "uswrf"]
    #[unit = "Wm-2"]
    UpwardShortWaveRadiationFlux = 193,
    #[description = "uv b downward solar flux"]
    #[abbrev = "duvb"]
    #[unit = "Wm-2"]
    UVBDownwardSolarFlux = 194,
    #[description = "clear sky uv b downward solar flux"]
    #[abbrev = "cduvb"]
    #[unit = "Wm-2"]
    ClearSkyUVBDownwardSolarFlux = 195,
    #[description = "clear sky downward solar flux"]
    #[abbrev = "csdsf"]
    #[unit = "Wm-2"]
    ClearSkyDownwardSolarFlux = 196,
    #[description = "solar radiative heating rate"]
    #[abbrev = "swhr"]
    #[unit = "Ks-1"]
    SolarRadiativeHeatingRate = 197,
    #[description = "clear sky upward solar flux"]
    #[abbrev = "csusf"]
    #[unit = "Wm-2"]
    ClearSkyUpwardSolarFlux = 198,
    #[description = "cloud forcing net solar flux"]
    #[abbrev = "cfnsf"]
    #[unit = "Wm-2"]
    CloudForcingNetSolarFlux = 199,
    #[description = "visible beam downward solar flux"]
    #[abbrev = "vbdsf"]
    #[unit = "Wm-2"]
    VisibleBeamDownwardSolarFlux = 200,
    #[description = "visible diffuse downward solar flux"]
    #[abbrev = "vddsf"]
    #[unit = "Wm-2"]
    VisibleDiffuseDownwardSolarFlux = 201,
    #[description = "near ir beam downward solar flux"]
    #[abbrev = "nbdsf"]
    #[unit = "Wm-2"]
    NearIrBeamDownwardSolarFlux = 202,
    #[description = "near ir diffuse downward solar flux"]
    #[abbrev = "nddsf"]
    #[unit = "Wm-2"]
    NearIrDiffuseDownwardSolarFlux = 203,
    #[description = "downward total radiation flux"]
    #[abbrev = "dtrf"]
    #[unit = "Wm-2"]
    DownwardTotalRadiationFlux = 204,
    #[description = "upward total radiation flux"]
    #[abbrev = "utrf"]
    #[unit = "Wm-2"]
    UpwardTotalRadiationFlux = 205,
    #[description = "diffuse short wave radiation flux, clear sky"]
    #[abbrev = "dfswrflxcs"]
    #[unit = "Wm-2"]
    DiffuseShortWaveRadiationFluxClearSky = 206,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepMassProduct {
    #[description = "mslp (eta model reduction)"]
    #[abbrev = "MSLET"]
    #[unit = "pa"]
    MSLP = 192,
    #[description = "zonal flux of gravity wave stress"]
    #[abbrev = "UGWD"]
    #[unit = "Nm-2"]
    ZonalFluxGravityWaveStress = 194,
    #[description = "meridional flux of gravity wave stress"]
    #[abbrev = "VGWD"]
    #[unit = "Nm-2"]
    MeridionalFluxGravityWaveStress = 195,
    #[description = "planetary boundary layer height (NCEP)"]
    #[abbrev = "HPBL"]
    #[unit = "m"]
    PlanetaryBoundaryLayerHeightNcep = 196,
    #[description = "mslp (maps system reduction)"]
    #[abbrev = "MSLMA"]
    #[unit = "pa"]
    MSLPMaps = 198,
    #[description = "pressure of level from which parcel was lifted"]
    #[abbrev = "PLPL"]
    #[unit = "pa"]
    PressureOfLiftedParcel = 200,
    #[description = "layer thickness"]
    #[abbrev = "LAYTH"]
    #[unit = "m"]
    LayerThickness = 205,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepForecastRadarImagery {
    #[description = "reflectivity"]
    #[abbrev = "REFD"]
    #[unit = "dB"]
    Reflectivity = 195,
    #[description = "composite reflectivity"]
    #[abbrev = "REFC"]
    #[unit = "dB"]
    CompositeReflectivity = 196,
    #[description = "hourly maximum of simulated reflectivity"]
    #[abbrev = "MAXREF"]
    #[unit = "dB"]
    HourlyMaxSimulatedReflectivity = 198,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepElectromagnetics {
    #[abbrev = "LTNG"]
    #[unit = "nondim"]
    Lightning = 192,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepThermodynamicStabilityProduct {
    #[description = "leaf area index"]
    #[abbrev = "LAI"]
    #[unit = "numeric"]
    LeafAreaIndex = 198,
    #[description = "surface lifted index (NCEP)"]
    #[abbrev = "LFTX"]
    #[unit = "K"]
    SurfaceLiftedIndexNcep = 192,
    #[description = "best (4 layer) lifted index (NCEP)"]
    #[abbrev = "4LFTX"]
    #[unit = "K"]
    Best4LayerLiftedIndexNcep = 193,
    #[description = "hourly maximum of updraft helicity"]
    #[abbrev = "MXUPHL"]
    #[unit = "m2s-2"]
    HourlyMaxUpdraftHelicity = 199,
    #[description = "hourly minimum of updraft helicity"]
    #[abbrev = "MNUPHL"]
    #[unit = "m2s-2"]
    HourlyMinUpdraftHelicity = 200,
    #[description = "downdraft CAPE"]
    #[abbrev = "DCAPE"]
    #[unit = "Jkg-1"]
    DowndraftCAPE = 203,
    #[description = "effective layer height"]
    #[abbrev = "EFHL"]
    #[unit = "m"]
    EffectiveLayerHeight = 204,
    #[description = "effective storm relative helicity"]
    #[abbrev = "ESP"]
    #[unit = "m2s-2"]
    EffectiveStormRelativeHelicity = 205,
    #[description = "critical angle"]
    #[abbrev = "CANGLE"]
    #[unit = "degree"]
    CriticalAngle = 206,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepPhysicalAtmosphericProperties {
    #[description = "tornado probability"]
    #[abbrev = "TORPROB"]
    #[unit = "%"]
    TornadoProbability = 197,
    #[description = "hail probability"]
    #[abbrev = "HAILPROB"]
    #[unit = "%"]
    HailProbability = 198,
    #[description = "wind probability"]
    #[abbrev = "WINDPROB"]
    #[unit = "%"]
    WindProbability = 199,
    #[description = "turbulence potential forecast index"]
    #[abbrev = "TPFI"]
    #[unit = "nondim"]
    TurbulencePotentialForecastIndex = 219,
    #[description = "snow level"]
    #[abbrev = "SNOWLVL"]
    #[unit = "m"]
    SnowLevel = 236,
    #[description = "dry thunderstorm probability"]
    #[abbrev = "DRYTPROB"]
    #[unit = "%"]
    DryThunderstormProbability = 237,
    #[description = "ellrod index"]
    #[abbrev = "ELLINX"]
    #[unit = "nondim"]
    EllrodIndex = 238,
    #[description = "craven-wiedenfeld aggregate severe parameter"]
    #[abbrev = "CWASP"]
    #[unit = "numeric"]
    CravenWiedenfeldAggregateSevereParameter = 239,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepTraceGasesProduct {
    #[description = "ozone mixing ratio"]
    #[abbrev = "O3MR"]
    #[unit = "kgkg-1"]
    OzoneMixingRatio192 = 192,
    #[description = "ozone concentration"]
    #[abbrev = "OZCON"]
    #[unit = "ppb"]
    OzoneConcentration = 193,
    #[description = "categorical ozone concentration"]
    #[abbrev = "OZCAT"]
    #[unit = "nondim"]
    CategoricalOzoneConcentration = 194,
    #[description = "ozone vertical diffusion"]
    #[abbrev = "VDFOZ"]
    #[unit = "kgkg-1s-1"]
    OzoneVerticalDiffusion = 195,
    #[description = "ozone production"]
    #[abbrev = "POZ"]
    #[unit = "kgkg-1s-1"]
    OzoneProduction = 196,
    #[description = "ozone tendency"]
    #[abbrev = "TOZ"]
    #[unit = "kgkg-1s-1"]
    OzoneTendency = 197,
    #[description = "ozone production from temperature term"]
    #[abbrev = "POZT"]
    #[unit = "kgkg-1s-1"]
    OzoneProductionFromTemperatureTerm = 198,
    #[description = "ozone production from column ozone term"]
    #[abbrev = "POZO"]
    #[unit = "kgkg-1s-1"]
    OzoneProductionFromColumnOzoneTerm = 199,
    #[description = "ozone daily max from 1-hour average"]
    #[abbrev = "OZMAX1"]
    #[unit = "ppbV"]
    OzoneDailyMaxFrom1HourAverage = 200,
    #[description = "ozone daily max from 8-hour average"]
    #[abbrev = "OZMAX8"]
    #[unit = "ppbV"]
    OzoneDailyMaxFrom8HourAverage = 201,
    #[description = "pm 2.5 daily max from 1-hour average"]
    #[abbrev = "PDMAX1"]
    #[unit = "ug m-3"]
    PmDailyMaxFrom1HourAverage = 202,
    #[description = "pm 2.5 daily max from 24-hour average"]
    #[abbrev = "PDMAX24"]
    #[unit = "ug m-3"]
    PmDailyMaxFrom24HourAverage = 203,
    #[description = "acetaldehyde and higher aldehydes"]
    #[abbrev = "ALD2"]
    #[unit = "ppbV"]
    AcetaldehydeAndHigherAldehydes = 204,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepAerosolProduct {
    #[description = "particulate matter (coarse)"]
    #[abbrev = "PMTC"]
    #[unit = "ug m-3"]
    ParticulateMatterCoarse = 192,
    #[description = "particulate matter (fine)"]
    #[abbrev = "PMTF"]
    #[unit = "ug m-3"]
    ParticulateMatterFine = 193,
    #[description = "particulate matter (fine)"]
    #[abbrev = "LPMTF"]
    #[unit = "log10 (ug m-3)"]
    LogParticulateMatterFine = 194,
    #[description = "integrated column particulate matter (fine)"]
    #[abbrev = "LIPMF"]
    #[unit = "log10 (ug m-3)"]
    LogIntegratedColumnParticulateMatterFine = 195,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepVegetationProduct {
    #[description = "volumetric soil moisture content (NCEP)"]
    #[abbrev = "SOILW"]
    #[unit = "proportion"]
    VolumetricSoilMoistureContentNcep = 192,
    #[description = "ground heat flux (NCEP)"]
    #[abbrev = "GFLUX"]
    #[unit = "Wm-2"]
    GroundHeatFluxNcep = 193,
    #[description = "moisture availability (NCEP)"]
    #[abbrev = "MSTAV"]
    #[unit = "%"]
    MoistureAvailabilityNcep = 194,
    #[description = "plant canopy surface water (NCEP)"]
    #[abbrev = "CNWAT"]
    #[unit = "kgm-2"]
    PlantCanopySurfaceWaterNcep = 196,
    #[description = "vegetation type"]
    #[abbrev = "VGTYP"]
    #[unit = "integer"]
    VegetationType = 198,
    #[description = "wilting point"]
    #[abbrev = "WILT"]
    #[unit = "fraction"]
    WiltingPoint = 201,
    #[description = "seasonally minimum green vegetation fraction"]
    #[abbrev = "VEGMIN"]
    #[unit = "%"]
    SeasonalMinGreenVegetationFraction = 231,
    #[description = "seasonally maximum green vegetation fraction"]
    #[abbrev = "VEGMAX"]
    #[unit = "%"]
    SeasonalMaxGreenVegetationFraction = 232,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepSoilProduct {
    #[description = "liquid volumetric soil moisture (non frozen)"]
    #[abbrev = "SOILL"]
    #[unit = "proportion"]
    LiquidVolumetricSoilMoistureNonFrozen = 192,
    #[description = "field capacity"]
    #[abbrev = "FLDCP"]
    #[unit = "proportion"]
    FieldCapacity = 200,
    #[description = "field capacity"]
    #[abbrev = "FLDCP"]
    #[unit = "proportion"]
    FieldCapacityNcep = 203,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepWavesProduct {
    #[description = "wave steepness"]
    #[abbrev = "WSTP"]
    #[unit = "porportion"]
    WaveSteepness = 192,
    #[description = "wave length"]
    #[abbrev = "WLENG"]
    #[unit = "-"]
    WaveLength = 193,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepSurfacePropertiesProduct {
    #[description = "total water level accounting for tide, wind and waves"]
    #[abbrev = "TWLWAV"]
    #[unit = "m"]
    TotalWaterLevelTideWindWaves = 205,
    #[description = "total water level increase due to waves"]
    #[abbrev = "RUNUP"]
    #[unit = "m"]
    TotalWaterLevelIncreaseWaves = 206,
    #[description = "mean water level increase due to waves"]
    #[abbrev = "SETUP"]
    #[unit = "m"]
    MeanWaterLevelIncreaseWaves = 207,
    #[description = "time varying water level increase due to waves"]
    #[abbrev = "SWASH"]
    #[unit = "m"]
    TimeVaryingWaterLevelIncreaseWaves = 208,
    #[description = "total water level above dune toe"]
    #[abbrev = "TWLDT"]
    #[unit = "m"]
    TotalWaterLevelAboveDuneToe = 209,
    #[description = "total water level above dune crest"]
    #[abbrev = "TWLDC"]
    #[unit = "m"]
    TotalWaterLevelAboveDuneCrest = 210,
    #[description = "erosion occurrence probability"]
    #[abbrev = "EROSNP"]
    #[unit = "%"]
    ErosionOccuranceProbability = 252,
    #[description = "overwash occurrence probability"]
    #[abbrev = "OWASHP"]
    #[unit = "%"]
    OverwashOccuranceProbability = 253,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum NcepMiscellaneous {
    #[description = "latitude"]
    #[abbrev = "NLAT"]
    #[unit = "degrees"]
    Latitude = 192,
    #[description = "east longitude"]
    #[abbrev = "ELON"]
    #[unit = "degrees"]
    EastLongitude = 193,
    Missing = 255,
}

#[repr(u8)]
#[derive(Eq, PartialEq, Debug, DisplayDescription, FromValue, ToParameter)]
pub enum SpaceNcepLocal {
    #[description = "simulated brightness temperature for GOES 12, channel 3"]
    #[abbrev = "SBT123"]
    #[unit = "K"]
    SimulatedBrightnessTempGOES12Ch3 = 1,
    #[description = "simulated brightness temperature for GOES 12, channel 4"]
    #[abbrev = "SBT124"]
    #[unit = "K"]
    SimulatedBrightnessTempGOES12Ch4 = 2,
    #[description = "simulated brightness temperature for GOES 11, channel 3"]
    #[abbrev = "SBT113"]
    #[unit = "K"]
    SimulatedBrightnessTempGOES11Ch3 = 7,
    #[description = "simulated brightness temperature for GOES 11, channel 4"]
    #[abbrev = "SBT114"]
    #[unit = "K"]
    SimulatedBrightnessTempGOES11Ch4 = 8,
    Missing = 255,
}

pub fn ncep_parameter(discipline: u8, category: u8, number: u8) -> Option<Parameter> {
    match (discipline, category) {
        (0, 0) => lookup!(NcepTemperatureProduct, number),
        (0, 1) => lookup!(NcepMoistureProduct, number),
        (0, 2) => lookup!(NcepMomentumProduct, number),
        (0, 3) => lookup!(NcepMassProduct, number),
        (0, 4) => lookup!(NcepShortWaveRadiationProduct, number),
        (0, 6) => lookup!(NcepCloudProduct, number),
        (0, 7) => lookup!(NcepThermodynamicStabilityProduct, number),
        (0, 13) => lookup!(NcepAerosolProduct, number),
        (0, 14) => lookup!(NcepTraceGasesProduct, number),
        (0, 16) => lookup!(NcepForecastRadarImagery, number),
        (0, 17) => lookup!(NcepElectromagnetics, number),
        (0, 19) => lookup!(NcepPhysicalAtmosphericProperties, number),
        (0, 191) => lookup!(NcepMiscellaneous, number),
        (2, 0) => lookup!(NcepVegetationProduct, number),
        (2, 3) => lookup!(NcepSoilProduct, number),
        (3, 192) => lookup!(SpaceNcepLocal, number),
        (10, 0) => lookup!(NcepWavesProduct, number),
        (10, 3) => lookup!(NcepSurfacePropertiesProduct, number),
        (209, _) => multiradar_parameter(category, number),
        _ => None,
    }
}

pub fn ncep_category(discipline: u8, category: u8) -> &'static str {
    match (discipline, category) {
        (3, 192) => "ncep local",
        (209, _) => multiradar_category(category),
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use crate::templates::product::parameters::{category, parameter, NCEP};

    #[test]
    fn ncep_local_aerosol_parameters() {
        // GRIB2 table 4.2-0-13 (meteorological products, aerosols). Numbers 192-254
        // are reserved for local use; these are NCEP's definitions.
        // Reference: https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/grib2_table4-2-0-13.shtml
        let aerot = parameter(NCEP, 0, 13, 0).unwrap();
        assert_eq!(aerot.abbrev, "AEROT");

        let pmtc = parameter(NCEP, 0, 13, 192).unwrap();
        assert_eq!(pmtc.abbrev, "PMTC");
        assert_eq!(pmtc.name, "particulatemattercoarse");
        assert_eq!(pmtc.unit, "ug m-3");

        let pmtf = parameter(NCEP, 0, 13, 193).unwrap();
        assert_eq!(pmtf.abbrev, "PMTF");
        assert_eq!(pmtf.name, "particulatematterfine");
        assert_eq!(pmtf.unit, "ug m-3");

        let lpmtf = parameter(NCEP, 0, 13, 194).unwrap();
        assert_eq!(lpmtf.abbrev, "LPMTF");
        assert_eq!(lpmtf.unit, "log10 (ug m-3)");

        let lipmf = parameter(NCEP, 0, 13, 195).unwrap();
        assert_eq!(lipmf.abbrev, "LIPMF");

        assert_eq!(category(NCEP, 0, 13), "aerosols");
    }

    #[test]
    fn ncep_local_trace_gas_parameters() {
        // GRIB2 table 4.2-0-14 (trace gases) NCEP local numbers 195-204.
        // Reference: https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/grib2_table4-2-0-14.shtml
        let ozmax1 = parameter(NCEP, 0, 14, 200).unwrap();
        assert_eq!(ozmax1.abbrev, "OZMAX1");
        assert_eq!(ozmax1.unit, "ppbV");

        let pdmax1 = parameter(NCEP, 0, 14, 202).unwrap();
        assert_eq!(pdmax1.abbrev, "PDMAX1");
        assert_eq!(pdmax1.name, "pmdailymaxfrom1houraverage");
        assert_eq!(pdmax1.unit, "ug m-3");

        let pdmax24 = parameter(NCEP, 0, 14, 203).unwrap();
        assert_eq!(pdmax24.abbrev, "PDMAX24");

        // Already supported entries must keep working
        assert_eq!(parameter(NCEP, 0, 14, 193).unwrap().abbrev, "OZCON");
    }
}
