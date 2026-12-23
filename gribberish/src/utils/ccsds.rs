//! Pure Rust decoder for CCSDS 121.0-B lossless compression (GRIB2 template 5.42).
//!
//! The coding is described in CCSDS 121.0-B-3; the handling of the options the standard
//! leaves open follows libaec, which is what the producers of GRIB files encode with.
//!
//! The input is a sequence of reference sample intervals (RSIs) of up to `rsi` blocks,
//! each block holding `block_size` samples coded with whichever option suited it best.
//! When the preprocessor is on, the first sample of each interval is stored outright and
//! the rest are prediction errors relative to the sample before.

use bitflags::bitflags;

use super::alloc::try_zeroed;
use super::bits::{load_be_u64, read_bits, read_run};
use super::scaling::Scaling;
use crate::error::GribberishError;

bitflags! {
    /// Compression options mask, as defined by libaec.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Flags: u8 {
        /// Samples are signed
        const AEC_DATA_SIGNED = 0b0000_0001;
        /// The preprocessor was applied
        const AEC_DATA_PREPROCESS = 0b0000_1000;
        /// Samples of 4 bits or less use the restricted set of code options
        const AEC_RESTRICTED =  0b0001_0000;
        /// Each reference sample interval is padded to a byte boundary
        const AEC_PAD_RSI =  0b0010_0000;
        // The others describe the layout of decoded samples in memory, or relax
        // checks on the encoder's parameters. The source may set any bits.
        const _ = !0;
    }
}

/// A run of this many zero blocks code stands for "remainder of segment".
const REMAINDER_OF_SEGMENT: u32 = 5;
/// Zero-block runs never cross a segment of this many blocks.
const SEGMENT_BLOCKS: usize = 64;
/// Longest block the one-byte block size field can describe.
const MAX_BLOCK_SIZE: usize = 256;

/// Sample pairs of the second extension option, indexed by their code number.
const SECOND_EXTENSION: [(u32, u32); 91] = {
    let mut table = [(0, 0); 91];
    let mut index = 0;
    let mut sum = 0;
    while sum < 13 {
        let mut second = 0;
        while second <= sum {
            table[index] = (sum - second, second);
            index += 1;
            second += 1;
        }
        sum += 1;
    }
    table
};

fn error(message: impl Into<String>) -> GribberishError {
    GribberishError::MessageError(format!("CCSDS decoding failed: {}", message.into()))
}

/// Compression parameters from section 5.
#[derive(Clone, Copy, Debug)]
pub struct Parameters {
    pub bits_per_sample: usize,
    pub block_size: usize,
    /// Reference sample interval, in blocks
    pub rsi: usize,
    pub options: u8,
}

impl Parameters {
    /// Reject values no encoder produces, which neither decoder can cope with.
    pub fn validate(&self) -> Result<(), GribberishError> {
        let Parameters {
            bits_per_sample,
            block_size,
            rsi,
            ..
        } = *self;
        if !(1..=32).contains(&bits_per_sample) {
            return Err(error(format!("invalid sample size {bits_per_sample}")));
        }
        // The second extension option codes samples in pairs.
        if block_size == 0 || block_size % 2 != 0 || block_size > MAX_BLOCK_SIZE {
            return Err(error(format!("invalid block size {block_size}")));
        }
        if rsi == 0 {
            return Err(error("invalid reference sample interval 0"));
        }
        Ok(())
    }
}

/// Decode up to `count` samples and scale them. Fewer are returned if the input ends
/// early. The result has room for `capacity` values.
pub fn extract_ccsds_data(
    data: &[u8],
    parameters: Parameters,
    count: usize,
    capacity: usize,
    scaling: Scaling,
) -> Result<Vec<f64>, GribberishError> {
    let mut decoder = Decoder::new(data, parameters)?;
    // Even a block of nothing but zeros takes a few bits, and one code covers at most a
    // segment, which bounds how much a payload can expand to.
    let most = data
        .len()
        .saturating_mul(8)
        .saturating_mul(SEGMENT_BLOCKS * parameters.block_size);
    let count = count.min(most);
    let mut values = try_zeroed(count, capacity)?;
    let decoded = decoder.decode(&mut values, scaling)?;
    values.truncate(decoded);
    Ok(values)
}

/// Reads codes from a bit stream. Reads past the end yield zeros and leave the position
/// beyond the end, which is checked once per block.
struct BitStream<'a> {
    data: &'a [u8],
    position: usize,
    end: usize,
}

impl BitStream<'_> {
    #[inline(always)]
    fn get(&mut self, width: usize) -> u32 {
        let value = read_bits(self.data, self.position, width);
        self.position += width;
        value
    }

    #[inline(always)]
    fn overrun(&self) -> bool {
        self.position > self.end
    }

    /// The next bits, most significant first. At least 57 of them are real; the rest,
    /// and any past the end of the input, are zero.
    #[inline(always)]
    fn peek(&self, position: usize) -> u64 {
        load_be_u64(self.data, position >> 3) << (position & 7)
    }

    /// Read one fundamental sequence per output: a count of zeros ended by a one.
    /// Returns false if the input ends first.
    #[inline(always)]
    fn fundamental_sequences(&mut self, mut store: impl FnMut(usize, u32), count: usize) -> bool {
        // `window` holds the bits from `position` on, shifted left as they are used, so
        // a set bit is always a real one.
        let mut position = self.position;
        let mut window = self.peek(position);
        for index in 0..count {
            let mut zeros = 0u32;
            while window == 0 {
                // No more ones among the bits loaded: reload from the first unused bit,
                // and step over whole windows of zeros.
                window = self.peek(position);
                if window == 0 {
                    if position >= self.end {
                        return false;
                    }
                    let usable = 64 - (position & 7);
                    zeros = u32::saturating_add(zeros, usable as u32);
                    position += usable;
                    window = self.peek(position);
                }
            }
            let run = window.leading_zeros();
            window = window << run << 1;
            position += run as usize + 1;
            store(index, zeros.saturating_add(run));
        }
        self.position = position;
        true
    }
}

struct Decoder<'a> {
    input: BitStream<'a>,
    parameters: Parameters,
    flags: Flags,
    id_bits: usize,
}

/// How a block's samples were obtained.
enum Block {
    /// This many samples are in the buffer
    Samples(usize),
    /// This many whole blocks of zeros
    Zeros(usize),
}

impl<'a> Decoder<'a> {
    fn new(data: &'a [u8], parameters: Parameters) -> Result<Self, GribberishError> {
        let Parameters {
            bits_per_sample,
            options,
            ..
        } = parameters;
        parameters.validate()?;
        let flags = Flags::from_bits_retain(options);
        let id_bits = match bits_per_sample {
            1..=2 if flags.contains(Flags::AEC_RESTRICTED) => 1,
            3..=4 if flags.contains(Flags::AEC_RESTRICTED) => 2,
            5..=8 if flags.contains(Flags::AEC_RESTRICTED) => {
                return Err(error(
                    "restricted code options need samples of 4 bits or less",
                ))
            }
            1..=8 => 3,
            9..=16 => 4,
            _ => 5,
        };
        if data.len() > usize::MAX / 16 {
            return Err(error("input too large"));
        }

        Ok(Decoder {
            input: BitStream {
                data,
                position: 0,
                end: data.len() * 8,
            },
            parameters,
            flags,
            id_bits,
        })
    }

    /// Fill `output`, returning how many samples the input held.
    fn decode(&mut self, output: &mut [f64], scaling: Scaling) -> Result<usize, GribberishError> {
        let Parameters {
            bits_per_sample,
            block_size,
            rsi,
            ..
        } = self.parameters;
        let preprocessed = self.flags.contains(Flags::AEC_DATA_PREPROCESS);
        let signed = self.flags.contains(Flags::AEC_DATA_SIGNED);
        let mut predictor = Predictor::new(bits_per_sample, signed);
        // Samples come out as they would be stored in one, two or four bytes.
        let storage_mask = match bits_per_sample {
            ..=8 => u8::MAX as u32,
            9..=16 => u16::MAX as u32,
            _ => u32::MAX,
        };

        let mut buffer = [0u32; MAX_BLOCK_SIZE];
        let mut low = [0u32; MAX_BLOCK_SIZE];
        let mut decoded = 0;
        while decoded < output.len() {
            let mut block = 0;
            while block < rsi && decoded < output.len() {
                let wanted = (output.len() - decoded).min(block_size);
                let has_reference = preprocessed && block == 0;
                let samples = &mut buffer[..block_size];
                let Some(kind) = self.block(samples, &mut low, wanted, has_reference, block)?
                else {
                    return Ok(decoded);
                };

                match kind {
                    Block::Samples(count) => {
                        let samples = &mut samples[..count];
                        if preprocessed {
                            predictor.undo(samples, has_reference);
                        }
                        for (value, &sample) in output[decoded..].iter_mut().zip(samples.iter()) {
                            *value = scaling.apply((sample & storage_mask) as f64);
                        }
                        decoded += count;
                        block += 1;
                    }
                    Block::Zeros(blocks) => {
                        // An error of zero repeats the sample before.
                        let sample = if preprocessed {
                            if has_reference {
                                predictor.undo(&mut samples[..1], true);
                            }
                            predictor.previous
                        } else {
                            0
                        };
                        let count = (blocks * block_size).min(output.len() - decoded);
                        output[decoded..][..count]
                            .fill(scaling.apply((sample & storage_mask) as f64));
                        decoded += count;
                        block += blocks;
                    }
                }
            }
            if self.flags.contains(Flags::AEC_PAD_RSI) {
                self.input.position = self.input.position.next_multiple_of(8);
            }
        }
        Ok(decoded)
    }

    /// Decode one coded data set into `samples`, or return `None` if the input ends
    /// before the `wanted` samples of it.
    #[inline(always)]
    fn block(
        &mut self,
        samples: &mut [u32],
        low: &mut [u32; MAX_BLOCK_SIZE],
        wanted: usize,
        has_reference: bool,
        block: usize,
    ) -> Result<Option<Block>, GribberishError> {
        let Parameters {
            bits_per_sample,
            block_size,
            rsi,
            ..
        } = self.parameters;
        let input = &mut self.input;
        let coded = has_reference as usize;

        let id = input.get(self.id_bits);
        let complete = if id == 0 {
            // Low entropy: one more bit selects the option.
            let second_extension = input.get(1) == 1;
            if has_reference {
                samples[0] = input.get(bits_per_sample);
            }
            if input.overrun() {
                return Ok(None);
            }
            if second_extension {
                // Each code is a pair of samples; the reference sample, if there is one,
                // displaces the first of the first pair.
                let mut invalid = false;
                let complete = input.fundamental_sequences(
                    |pair, code| match SECOND_EXTENSION.get(code as usize) {
                        Some(&(first, second)) => {
                            if pair != 0 || !has_reference {
                                samples[2 * pair] = first;
                            }
                            samples[2 * pair + 1] = second;
                        }
                        None => invalid = true,
                    },
                    wanted.div_ceil(2),
                );
                if invalid {
                    return Err(error("invalid second extension code"));
                }
                complete
            } else {
                let mut code = 0;
                if !input.fundamental_sequences(|_, zeros| code = zeros, 1) {
                    return Ok(None);
                }
                let blocks = match code.saturating_add(1) {
                    REMAINDER_OF_SEGMENT => {
                        (rsi - block).min(SEGMENT_BLOCKS - block % SEGMENT_BLOCKS)
                    }
                    blocks if blocks > REMAINDER_OF_SEGMENT => blocks as usize - 1,
                    blocks => blocks as usize,
                };
                if blocks > rsi - block {
                    return Err(error("zero blocks run past the reference sample interval"));
                }
                return Ok(Some(Block::Zeros(blocks)));
            }
        } else if id == (1 << self.id_bits) - 1 {
            // Uncompressed
            read_run(
                input.data,
                input.position,
                bits_per_sample,
                &mut samples[..wanted],
            );
            input.position += wanted * bits_per_sample;
            true
        } else {
            // Sample splitting: the high parts of every sample as fundamental sequences,
            // then `k` low bits of each.
            let k = id - 1;
            if has_reference {
                samples[0] = input.get(bits_per_sample);
            }
            let samples = &mut samples[coded..block_size];
            // Without low bits nothing follows the high parts, so stop as soon as
            // possible in the last block.
            let high_parts = if k == 0 {
                wanted - coded
            } else {
                samples.len()
            };
            let complete =
                input.fundamental_sequences(|index, high| samples[index] = high << k, high_parts);
            if complete && k != 0 {
                let wanted = wanted - coded;
                let low = &mut low[..wanted];
                read_run(input.data, input.position, k as usize, low);
                input.position += wanted * k as usize;
                for (sample, &low) in samples.iter_mut().zip(low.iter()) {
                    *sample |= low;
                }
            }
            complete
        };

        Ok((complete && !input.overrun()).then_some(Block::Samples(wanted)))
    }
}

/// Undoes the unit-delay predictor and prediction error mapping.
struct Predictor {
    previous: u32,
    max: u32,
    sign_bit: u32,
    signed: bool,
}

impl Predictor {
    fn new(bits_per_sample: usize, signed: bool) -> Self {
        let all_ones = u32::MAX >> (32 - bits_per_sample);
        Predictor {
            previous: 0,
            max: if signed { all_ones >> 1 } else { all_ones },
            sign_bit: 1 << (bits_per_sample - 1),
            signed,
        }
    }

    /// Replace the mapped prediction errors in `samples` with the samples themselves.
    #[inline(always)]
    fn undo(&mut self, samples: &mut [u32], has_reference: bool) {
        let mut errors = &mut *samples;
        if has_reference {
            let Some((reference, rest)) = errors.split_first_mut() else {
                return;
            };
            if self.signed {
                // Sign extend
                *reference = (*reference ^ self.sign_bit).wrapping_sub(self.sign_bit);
            }
            self.previous = *reference;
            errors = rest;
        }

        let max = self.max;
        let mut previous = self.previous;
        // Small errors alternate between above and below the previous sample; once the
        // nearer end of the range is passed they only go the other way.
        if self.signed {
            for value in errors {
                let error = *value;
                let magnitude = (error >> 1) + (error & 1);
                let (room, far) = if (previous as i32) < 0 {
                    (
                        max.wrapping_add(previous).wrapping_add(1),
                        error.wrapping_sub(max).wrapping_sub(1),
                    )
                } else {
                    (max.wrapping_sub(previous), max.wrapping_sub(error))
                };
                previous = if magnitude <= room {
                    previous.wrapping_add(unfold(error))
                } else {
                    far
                };
                *value = previous;
            }
        } else {
            let middle = max / 2 + 1;
            for value in errors {
                let error = *value;
                let magnitude = (error >> 1) + (error & 1);
                let mirror = if previous & middle == 0 { 0 } else { max };
                previous = if magnitude <= mirror ^ previous {
                    previous.wrapping_add(unfold(error))
                } else {
                    mirror ^ error
                };
                *value = previous;
            }
        }
        self.previous = previous;
    }
}

/// Map 0, 1, 2, 3, 4... to 0, -1, 1, -2, 2...
#[inline(always)]
fn unfold(error: u32) -> u32 {
    (error >> 1) ^ (error & 1).wrapping_neg()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BitWriter {
        bytes: Vec<u8>,
        used: usize,
    }

    impl BitWriter {
        fn new() -> Self {
            BitWriter {
                bytes: vec![],
                used: 0,
            }
        }

        fn put(&mut self, value: u32, width: usize) -> &mut Self {
            for bit in (0..width).rev() {
                if self.used.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                let last = self.bytes.last_mut().unwrap();
                *last |= (((value >> bit) & 1) as u8) << (7 - self.used % 8);
                self.used += 1;
            }
            self
        }

        fn zeros_then_one(&mut self, zeros: usize) -> &mut Self {
            for _ in 0..zeros {
                self.put(0, 1);
            }
            self.put(1, 1)
        }
    }

    fn parameters(bits_per_sample: usize, rsi: usize, options: u8) -> Parameters {
        Parameters {
            bits_per_sample,
            block_size: 8,
            rsi,
            options,
        }
    }

    fn decode(data: &[u8], parameters: Parameters, count: usize) -> Vec<f64> {
        extract_ccsds_data(data, parameters, count, 0, Scaling::new(0, 0, 0.0)).unwrap()
    }

    #[test]
    fn extracts_24_bit_samples() {
        let samples = [
            0x000001, 0x000102, 0x010203, 0x102030, 0x234567, 0x789abc, 0xabcdef, 0xffffff,
        ];
        let mut stream = BitWriter::new();
        stream.put(31, 5);
        for sample in samples {
            stream.put(sample, 24);
        }
        assert_eq!(
            decode(&stream.bytes, parameters(24, 1, 0), 8),
            samples.map(|sample| sample as f64)
        );
        // Only as many samples as asked for, or as there are blocks of
        assert_eq!(decode(&stream.bytes, parameters(24, 1, 0), 3).len(), 3);
        assert_eq!(decode(&stream.bytes, parameters(24, 1, 0), 100).len(), 8);
    }

    #[test]
    fn splits_with_fundamental_sequences_longer_than_a_load() {
        let highs = [0usize, 200, 1, 57, 63, 64, 2, 130];
        let mut stream = BitWriter::new();
        stream.put(3, 4); // k = 2
        for high in highs {
            stream.zeros_then_one(high);
        }
        for low in 0..8 {
            stream.put(low % 4, 2);
        }
        let expected: Vec<f64> = highs
            .iter()
            .enumerate()
            .map(|(i, high)| (high * 4 + i % 4) as f64)
            .collect();
        assert_eq!(decode(&stream.bytes, parameters(16, 1, 0), 8), expected);
    }

    #[test]
    fn restricted_options_shorten_the_block_id() {
        let samples = [0u32, 3, 7, 1, 2, 6, 5, 4];
        for (options, id_bits) in [(0, 3), (Flags::AEC_RESTRICTED.bits(), 2)] {
            let mut stream = BitWriter::new();
            stream.put(u32::MAX, id_bits);
            for sample in samples {
                stream.put(sample, 3);
            }
            assert_eq!(
                decode(&stream.bytes, parameters(3, 1, options), 8),
                samples.map(|sample| sample as f64)
            );
        }
    }

    #[test]
    fn reference_samples_with_the_top_bit_set_do_not_panic() {
        // One zero block, whose reference sample repeats
        let mut stream = BitWriter::new();
        stream.put(0, 6).put(0xffff_fffe, 32).zeros_then_one(0);
        let preprocess = Flags::AEC_DATA_PREPROCESS.bits();
        assert_eq!(
            decode(&stream.bytes, parameters(32, 1, preprocess), 8),
            vec![4294967294.0; 8]
        );
        let signed = preprocess | Flags::AEC_DATA_SIGNED.bits();
        assert_eq!(
            decode(&stream.bytes, parameters(32, 1, signed), 8),
            vec![4294967294.0; 8]
        );
    }

    #[test]
    fn intervals_can_be_padded_to_whole_bytes() {
        // Two intervals of one uncompressed block each: 3 bits of block id and 40 of
        // samples, then 5 of padding.
        let padding = 5;
        for (options, padding) in [(0, 0), (Flags::AEC_PAD_RSI.bits(), padding)] {
            let mut stream = BitWriter::new();
            for start in [0, 16] {
                stream.put(7, 3);
                for sample in start..start + 8 {
                    stream.put(sample, 5);
                }
                stream.put(0, padding);
            }
            let expected: Vec<f64> = (0..8).chain(16..24).map(|s| s as f64).collect();
            assert_eq!(
                decode(&stream.bytes, parameters(5, 1, options), 16),
                expected
            );
        }
    }

    #[test]
    fn invalid_input_is_an_error() {
        let scaling = Scaling::new(0, 0, 0.0);
        let extract =
            |data: &[u8], parameters| extract_ccsds_data(data, parameters, 64, 0, scaling);

        for invalid in [
            parameters(0, 1, 0),
            parameters(33, 1, 0),
            parameters(8, 0, 0),
            parameters(8, 1, Flags::AEC_RESTRICTED.bits()),
            Parameters {
                block_size: 0,
                ..parameters(8, 1, 0)
            },
            Parameters {
                block_size: 9,
                ..parameters(8, 1, 0)
            },
        ] {
            assert!(extract(&[0; 64], invalid).is_err(), "{invalid:?}");
        }

        // More zero blocks than the interval holds
        let mut stream = BitWriter::new();
        stream.put(0, 5).zeros_then_one(3);
        assert!(extract(&stream.bytes, parameters(16, 2, 0)).is_err());

        // A second extension code outside the table
        let mut stream = BitWriter::new();
        stream.put(1, 5);
        for _ in 0..8 {
            stream.zeros_then_one(91);
        }
        assert!(extract(&stream.bytes, parameters(16, 2, 0)).is_err());

        // Nothing but zeros never completes a code
        assert!(extract(&[0; 64], parameters(16, 2, 0)).unwrap().is_empty());
        assert!(extract(&[], parameters(16, 2, 0)).unwrap().is_empty());
    }
}
