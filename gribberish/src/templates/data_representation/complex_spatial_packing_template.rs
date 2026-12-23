use crate::sections::data_representation::DataRepresentationSection;
use bitvec::prelude::*;

use crate::{
    error::GribberishError,
    templates::template::{Template, TemplateType},
    utils::{
        alloc::{try_filled, try_zeroed},
        bits::{bits_to_bytes, load_be_u64, read_bits},
        read_f32_from_bytes, read_u16_from_bytes, read_u32_from_bytes,
        scaling::Scaling,
        sums::accumulate,
    },
};

use super::{
    complex_groups::{Group, GroupHeader, Groups, MissingMarkers},
    tables::{
        GroupSplittingMethod, MissingValueManagement, OriginalFieldValue, SpatialDifferencingOrder,
    },
    DataRepresentationTemplate,
};

pub struct ComplexSpatialPackingDataRepresentationTemplate {
    data: Vec<u8>,
}

impl Template for ComplexSpatialPackingDataRepresentationTemplate {
    fn data(&self) -> &[u8] {
        self.data.as_slice()
    }

    fn template_number(&self) -> u16 {
        2
    }

    fn template_type(&self) -> TemplateType {
        TemplateType::DataRepresentation
    }

    fn template_name(&self) -> &str {
        "grid point data - complex packing with spatial differencing"
    }
}

impl ComplexSpatialPackingDataRepresentationTemplate {
    pub fn new(data: Vec<u8>) -> ComplexSpatialPackingDataRepresentationTemplate {
        ComplexSpatialPackingDataRepresentationTemplate { data }
    }

    pub fn reference_value(&self) -> f32 {
        read_f32_from_bytes(self.data.as_slice(), 11).unwrap_or(0.0)
    }

    pub fn binary_scale_factor(&self) -> i16 {
        as_signed!(
            read_u16_from_bytes(self.data.as_slice(), 15).unwrap_or(0),
            16,
            i16
        )
    }

    pub fn decimal_scale_factor(&self) -> i16 {
        as_signed!(
            read_u16_from_bytes(self.data.as_slice(), 17).unwrap_or(0),
            16,
            i16
        )
    }

    pub fn bit_count(&self) -> u8 {
        self.data[19]
    }

    pub fn original_field_value(&self) -> OriginalFieldValue {
        self.data[20].into()
    }

    pub fn group_splitting_method(&self) -> GroupSplittingMethod {
        self.data[21].into()
    }

    pub fn missing_value_management(&self) -> MissingValueManagement {
        self.data[22].into()
    }

    pub fn primary_missing_value_substitute(&self) -> f32 {
        read_f32_from_bytes(self.data.as_slice(), 23).unwrap_or(0.0)
    }

    pub fn secondary_missing_value_substitute(&self) -> f32 {
        read_f32_from_bytes(self.data.as_slice(), 27).unwrap_or(0.0)
    }

    pub fn number_of_groups(&self) -> u32 {
        read_u32_from_bytes(self.data.as_slice(), 31).unwrap()
    }

    pub fn group_width_reference(&self) -> u8 {
        self.data[35]
    }

    pub fn group_width_bits(&self) -> u8 {
        self.data[36]
    }

    pub fn group_length_reference(&self) -> u32 {
        read_u32_from_bytes(self.data.as_slice(), 37).unwrap()
    }

    pub fn group_length_increment(&self) -> u8 {
        self.data[41]
    }

    pub fn group_last_length(&self) -> u32 {
        read_u32_from_bytes(self.data.as_slice(), 42).unwrap()
    }

    pub fn group_length_bits(&self) -> u8 {
        self.data[46]
    }

    pub fn spatial_differencing_order(&self) -> SpatialDifferencingOrder {
        self.data[47].into()
    }

    pub fn number_of_octets_for_differencing(&self) -> u8 {
        self.data[48]
    }

    fn group_header(&self) -> GroupHeader {
        GroupHeader {
            group_count: self.number_of_groups() as usize,
            reference_bits: self.bit_count() as usize,
            width_reference: self.group_width_reference() as usize,
            width_bits: self.group_width_bits() as usize,
            length_reference: self.group_length_reference() as usize,
            length_increment: self.group_length_increment() as usize,
            last_length: self.group_last_length() as usize,
            length_bits: self.group_length_bits() as usize,
        }
    }

    fn scaling(&self) -> Scaling {
        Scaling::new(
            self.binary_scale_factor(),
            self.decimal_scale_factor(),
            self.reference_value(),
        )
    }
}

impl DataRepresentationTemplate<f64> for ComplexSpatialPackingDataRepresentationTemplate {
    fn compression_type(&self) -> String {
        "Complex Grid Packing with Spatial Differencing".into()
    }

    fn bit_count_per_datapoint(&self) -> usize {
        self.bit_count() as usize
    }

    fn unpack(&self, bits: &BitSlice<u8, Msb0>) -> Result<Vec<f64>, GribberishError> {
        self.unpack_bytes(&bits_to_bytes(bits), 0)
    }

    fn unpack_bytes(&self, data: &[u8], grid_points: usize) -> Result<Vec<f64>, GribberishError> {
        let count = DataRepresentationSection::from_data(&self.data).data_point_count();
        if self.number_of_groups() == 0 {
            // Decode zero-group constants as the reference value without scaling.
            // This follows a long-standing NCEP convention arising from a decimal-scaling bug:
            // https://www.cpc.ncep.noaa.gov/products/wesley/wgrib2/g2clib.html
            // We match wgrib2, ecCodes and GDAL default behavior.
            return try_filled(self.reference_value() as f64, count, grid_points);
        }

        // The original first value (or first two, for second order), then the overall
        // minimum of the differences, precede the group descriptors.
        let second_order = self.spatial_differencing_order() == SpatialDifferencingOrder::Second;
        let extra_octets = self.number_of_octets_for_differencing() as usize;
        if extra_octets > 4 {
            return Err(GribberishError::DataRepresentationTemplateError(format!(
                "Unsupported spatial differencing descriptor size of {extra_octets} octets"
            )));
        }
        let extra_bits = extra_octets * 8;
        let extra = |index: usize| -> i32 {
            if extra_bits == 0 {
                return 0;
            }
            let raw = read_bits(data, index * extra_bits, extra_bits);
            as_signed!(raw, extra_bits, i32)
        };
        let extra_count = if second_order { 3 } else { 2 };
        let first = extra(0);
        let second = if second_order { extra(1) } else { 0 };
        let minimum = extra(extra_count - 1);

        let mut groups = Groups::new(data, extra_count * extra_bits, self.group_header())?;
        let mut values = try_zeroed(groups.value_count(count)?, grid_points)?;
        let scaling = self.scaling();
        let missing = MissingMarkers::new(self.missing_value_management());
        let reference_bits = self.bit_count() as usize;
        let mut decoder = Decoder {
            output: values.as_mut_slice(),
            buffered: 0,
            differences: [0; BUFFER + LANES],
            missing: [false; BUFFER + LANES],
            check_missing: missing.any(),
            scaling,
            sums: Sums {
                second_order,
                previous: 0,
                step: 0,
            },
            // With both running sums starting at zero, these are the differences that
            // produce the stored values.
            seeds: if second_order {
                [first, second.wrapping_sub(first).wrapping_sub(first)]
            } else {
                [first, 0]
            },
            seeds_used: 0,
        };
        while let Some(group) = groups.next_group()? {
            // Packed values are offsets from the group reference and from the overall
            // minimum difference.
            let base = group.reference.wrapping_add(minimum as u32);
            if group.width == 0 {
                decoder.uniform_group(
                    group.length,
                    base,
                    missing.is_missing(group.reference, reference_bits),
                );
            } else {
                decoder.group(data, &group, base, missing);
            }
        }
        decoder.flush();

        Ok(values)
    }
}

/// Differences to collect before summing and scaling them. Groups are often only a dozen
/// or so values long, too few to do that efficiently one group at a time.
const BUFFER: usize = 2048;
/// Values handled together. Whole lanes are unpacked even at the end of a group, where the
/// surplus is overwritten by the group after.
const LANES: usize = 8;

/// Undoes spatial differencing over the stream of defined values.
struct Decoder<'a> {
    /// Values still to be written
    output: &'a mut [f64],
    buffered: usize,
    /// Two's complement, like the sums of them
    differences: [u32; BUFFER + LANES],
    missing: [bool; BUFFER + LANES],
    check_missing: bool,
    scaling: Scaling,
    sums: Sums,
    /// The first one or two values are stored outright, and the packed differences in
    /// their place are ignored in favour of these.
    seeds: [i32; 2],
    seeds_used: usize,
}

impl Decoder<'_> {
    /// Hand out buffer space for `length` values, in as many pieces as it takes. `fill`
    /// gets the piece's range in the buffer and the index of its first value.
    #[inline(always)]
    fn for_each_piece(
        &mut self,
        length: usize,
        mut fill: impl FnMut(&mut Self, std::ops::Range<usize>, usize),
    ) {
        let mut done = 0;
        while done < length {
            if self.buffered == BUFFER {
                self.flush();
            }
            let start = self.buffered;
            let count = (length - done).min(BUFFER - start);
            fill(self, start..start + count, done);
            self.buffered += count;
            done += count;
        }
    }

    /// Add a group whose values are all the same.
    fn uniform_group(&mut self, length: usize, difference: u32, missing: bool) {
        self.for_each_piece(length, |decoder, range, _| {
            decoder.differences[range.clone()].fill(difference);
            decoder.missing[range].fill(missing);
        });
    }

    #[inline(always)]
    fn group(&mut self, data: &[u8], group: &Group, base: u32, markers: MissingMarkers) {
        let width = group.width;
        let threshold = markers.threshold(width);
        self.for_each_piece(group.length, |decoder, range, done| {
            let mut position = group.position + done * width;
            let end = range.start + range.len().next_multiple_of(LANES);
            let lanes = decoder.differences[range.start..end]
                .as_chunks_mut::<LANES>()
                .0;
            let missing = decoder.missing[range.start..end].as_chunks_mut::<LANES>().0;
            for (lanes, missing) in lanes.iter_mut().zip(missing) {
                let raw = read_lanes(data, position, width);
                position += LANES * width;
                *lanes = raw.map(|raw| base.wrapping_add(raw));
                if decoder.check_missing {
                    *missing = raw.map(|raw| raw >= threshold);
                }
            }
        });
    }

    /// Sum and scale the buffered differences into the output.
    fn flush(&mut self) {
        let (output, rest) = std::mem::take(&mut self.output).split_at_mut(self.buffered);
        self.output = rest;
        let differences = &mut self.differences[..output.len()];
        let missing = &self.missing[..output.len()];
        self.buffered = 0;

        let seeds = if self.sums.second_order { 2 } else { 1 };
        let mut index = 0;
        while self.seeds_used < seeds && index < differences.len() {
            if !missing[index] {
                differences[index] = self.seeds[self.seeds_used] as u32;
                self.seeds_used += 1;
            }
            index += 1;
        }

        if self.check_missing && missing.contains(&true) {
            // Missing points are emitted as NaN and, crucially, are skipped by the
            // reconstruction: the encoder only differenced the defined values, so the
            // running sums must not advance across a gap (otherwise the second-order
            // sum diverges into garbage).
            for (differences, missing) in differences.chunks_mut(LANES).zip(missing.chunks(LANES)) {
                // Gaps tend to be large, so most lanes are all there or all missing.
                match missing.iter().filter(|&&missing| missing).count() {
                    0 => self.sums.integrate(differences),
                    LANES => {}
                    _ => {
                        for (difference, &missing) in differences.iter_mut().zip(missing) {
                            if !missing {
                                self.sums.integrate(std::slice::from_mut(difference));
                            }
                        }
                    }
                }
            }
            for ((output, &value), &missing) in output.iter_mut().zip(&*differences).zip(missing) {
                let scaled = self.scaling.apply(value as i32 as f64);
                *output = if missing { f64::NAN } else { scaled };
            }
            return;
        }

        self.sums.integrate(differences);
        for (output, &value) in output.iter_mut().zip(&*differences) {
            *output = self.scaling.apply(value as i32 as f64);
        }
    }
}

/// Running sums over the defined values.
struct Sums {
    second_order: bool,
    /// The most recent value
    previous: u32,
    /// How far that value was from the one before it
    step: u32,
}

impl Sums {
    /// Replace consecutive differences with the values they lead to.
    #[inline(always)]
    fn integrate(&mut self, differences: &mut [u32]) {
        if self.second_order {
            self.step = accumulate(differences, self.step);
        }
        self.previous = accumulate(differences, self.previous);
    }
}

/// Read consecutive `width`-bit fields starting at bit `position`.
#[inline(always)]
fn read_lanes(data: &[u8], position: usize, width: usize) -> [u32; LANES] {
    if width * LANES <= 57 {
        // All in one load
        let word = load_be_u64(data, position >> 3) << (position & 7);
        std::array::from_fn(|lane| ((word << (lane * width)) >> (64 - width)) as u32)
    } else {
        std::array::from_fn(|lane| read_bits(data, position + lane * width, width))
    }
}
