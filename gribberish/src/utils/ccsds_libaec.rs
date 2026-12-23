//! CCSDS decompression using libaec
//!
//! This module provides CCSDS lossless decompression functionality for GRIB2 files
//! using the libaec library. It is interchangeable with the pure Rust decoder in
//! [`super::ccsds`].

use super::alloc::try_zeroed;
use super::ccsds::Parameters;
use super::scaling::Scaling;
use crate::error::GribberishError;
use libaec_sys::*;
use std::ffi::c_int;
use thiserror::Error;

/// Errors that can occur during decompression
#[derive(Error, Debug)]
pub enum AecError {
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("Stream error: {0}")]
    Stream(String),
    #[error("Data error: {0}")]
    Data(String),
    #[error("Memory error: {0}")]
    Memory(String),
    #[error("Unknown error: {0}")]
    Unknown(c_int),
}

impl From<c_int> for AecError {
    fn from(code: c_int) -> Self {
        match code {
            AEC_CONF_ERROR => AecError::Config("Invalid configuration".to_string()),
            AEC_STREAM_ERROR => AecError::Stream("Stream processing error".to_string()),
            AEC_DATA_ERROR => AecError::Data("Invalid input data".to_string()),
            AEC_MEM_ERROR => AecError::Memory("Memory allocation error".to_string()),
            _ => AecError::Unknown(code),
        }
    }
}

impl From<AecError> for GribberishError {
    fn from(error: AecError) -> Self {
        GribberishError::MessageError(format!("CCSDS decoding failed: {error}"))
    }
}

/// CCSDS decoder for decompressing GRIB2 data
pub struct Decoder {
    stream: aec_stream,
}

impl Decoder {
    /// Create a new CCSDS decoder
    pub fn new(parameters: Parameters) -> Result<Self, AecError> {
        let mut stream = unsafe { std::mem::zeroed::<aec_stream>() };

        // Configure the stream
        stream.bits_per_sample = parameters.bits_per_sample as u32;
        stream.block_size = parameters.block_size as u32;
        stream.rsi = parameters.rsi as u32;

        // How samples are laid out in memory is ours to choose rather than the file's:
        // big-endian, in the one, two or four bytes given by `storage_size`.
        stream.flags = (parameters.options as u32 & !AEC_DATA_3BYTE) | AEC_DATA_MSB;

        // Initialize decoder
        let result = unsafe { aec_decode_init(&mut stream) };
        if result != AEC_OK as c_int {
            return Err(AecError::from(result));
        }

        Ok(Self { stream })
    }

    /// Decode compressed data into `output`, returning how many bytes were written
    pub fn decode(&mut self, input: &[u8], output: &mut [u8]) -> Result<usize, AecError> {
        // Set up input/output buffers
        self.stream.next_in = input.as_ptr();
        self.stream.avail_in = input.len();
        self.stream.next_out = output.as_mut_ptr();
        self.stream.avail_out = output.len();

        // Decode
        let result = unsafe { aec_decode(&mut self.stream, AEC_FLUSH as i32) };
        if result as u32 != AEC_OK {
            return Err(AecError::from(result));
        }

        Ok(output.len().saturating_sub(self.stream.avail_out))
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            aec_decode_end(&mut self.stream);
        }
    }
}

/// Bytes libaec stores each decoded sample in, without `AEC_DATA_3BYTE`
fn storage_size(bits_per_sample: usize) -> usize {
    match bits_per_sample {
        ..=8 => 1,
        9..=16 => 2,
        _ => 4,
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
    parameters.validate()?;
    if data.is_empty() || count == 0 {
        return try_zeroed(0, capacity);
    }

    let mut decoder = Decoder::new(parameters)?;
    let storage_size = storage_size(parameters.bits_per_sample);
    let mut bytes = Vec::new();
    count
        .checked_mul(storage_size)
        .and_then(|len| {
            bytes.try_reserve_exact(len).ok()?;
            bytes.resize(len, 0u8);
            Some(())
        })
        .ok_or_else(|| AecError::Memory(format!("cannot allocate {count} samples")))?;
    let written = decoder.decode(data, &mut bytes)?;
    bytes.truncate(written);

    let mut values = try_zeroed(written / storage_size, capacity)?;
    match storage_size {
        1 => {
            for (value, &sample) in values.iter_mut().zip(&bytes) {
                *value = scaling.apply(sample as f64);
            }
        }
        2 => {
            for (value, &sample) in values.iter_mut().zip(bytes.as_chunks::<2>().0) {
                *value = scaling.apply(u16::from_be_bytes(sample) as f64);
            }
        }
        _ => {
            for (value, &sample) in values.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *value = scaling.apply(u32::from_be_bytes(sample) as f64);
            }
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::ccsds;

    const PREPROCESS: u8 = AEC_DATA_PREPROCESS as u8;
    const SIGNED: u8 = AEC_DATA_SIGNED as u8;
    const RESTRICTED: u8 = AEC_RESTRICTED as u8;

    fn unscaled() -> Scaling {
        Scaling::new(0, 0, 0.0)
    }

    /// Compress big-endian samples of `storage_size` bytes.
    fn encode(samples: &[u32], parameters: Parameters) -> Vec<u8> {
        let size = storage_size(parameters.bits_per_sample);
        let input: Vec<u8> = samples
            .iter()
            .flat_map(|sample| sample.to_be_bytes()[4 - size..].to_vec())
            .collect();
        let mut output = vec![0u8; input.len() * 2 + 1024];
        unsafe {
            let mut stream = std::mem::zeroed::<aec_stream>();
            stream.bits_per_sample = parameters.bits_per_sample as u32;
            stream.block_size = parameters.block_size as u32;
            stream.rsi = parameters.rsi as u32;
            stream.flags = parameters.options as u32 | AEC_DATA_MSB;
            stream.next_in = input.as_ptr();
            stream.avail_in = input.len();
            stream.next_out = output.as_mut_ptr();
            stream.avail_out = output.len();
            assert_eq!(aec_buffer_encode(&mut stream), AEC_OK as c_int);
            output.truncate(stream.total_out);
        }
        output
    }

    /// Fields that between them make the encoder use every code option.
    fn samples(kind: usize, count: usize, bits: usize) -> Vec<u32> {
        let mut state = 0x2545_f491_4f6c_dd1du64 ^ (kind as u64) << 32 ^ bits as u64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) as u32
        };
        let max = u32::MAX >> (32 - bits);
        let mut walk = max / 3;
        (0..count)
            .map(|i| {
                match kind {
                    0 => random() & max,
                    1 => max,
                    2 => 0,
                    // Long constant runs with occasional steps
                    3 => {
                        if random() % 700 == 0 {
                            walk = random() & max;
                        }
                        walk
                    }
                    // Mostly zero differences
                    4 => {
                        if random() % 9 == 0 {
                            walk = walk.wrapping_add(1) & max;
                        }
                        walk
                    }
                    // Smooth with noise of growing size
                    _ => {
                        let noise = max.min(1 << (i / 97 % bits));
                        walk = walk.wrapping_add(random() % noise.max(1)) & max;
                        walk
                    }
                }
            })
            .collect()
    }

    // Not covered: `AEC_PAD_RSI`, which libaec's encoder ignores unless built to support it.
    #[test]
    fn both_decoders_reproduce_what_libaec_encodes() {
        for bits_per_sample in 1..=32 {
            for options in [
                0,
                PREPROCESS,
                PREPROCESS | SIGNED,
                PREPROCESS | RESTRICTED,
                RESTRICTED,
            ] {
                if options & RESTRICTED != 0 && bits_per_sample > 4
                    || options & SIGNED != 0 && bits_per_sample == 1
                {
                    continue;
                }
                for (block_size, rsi) in [(8, 1), (16, 128), (32, 100), (64, 3)] {
                    let parameters = Parameters {
                        bits_per_sample,
                        block_size,
                        rsi,
                        options,
                    };
                    for kind in 0..6 {
                        for count in [1, 37, 5003] {
                            let samples = samples(kind, count, bits_per_sample);
                            let encoded = encode(&samples, parameters);
                            // Negative samples come back sign extended to the size they are
                            // stored in.
                            let sign_bits = match options & SIGNED {
                                0 => 0,
                                _ => 32 - bits_per_sample,
                            };
                            let storage_mask = u32::MAX >> (32 - 8 * storage_size(bits_per_sample));
                            let sign_extend = |sample: u32| match sign_bits {
                                0 => sample,
                                _ => ((sample << sign_bits) as i32 >> sign_bits) as u32,
                            };
                            let expected: Vec<f64> = samples
                                .iter()
                                .map(|&s| sign_extend(s))
                                .map(|s| (s & storage_mask) as f64)
                                .collect();
                            for (name, decoded) in [
                                (
                                    "rust",
                                    ccsds::extract_ccsds_data(
                                        &encoded,
                                        parameters,
                                        count,
                                        0,
                                        unscaled(),
                                    ),
                                ),
                                (
                                    "libaec",
                                    extract_ccsds_data(&encoded, parameters, count, 0, unscaled()),
                                ),
                            ] {
                                assert!(
                                    decoded.unwrap() == expected,
                                    "{name} kind {kind} count {count} {parameters:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn invalid_input_is_an_error() {
        let valid = Parameters {
            bits_per_sample: 16,
            block_size: 32,
            rsi: 128,
            options: 0,
        };
        for invalid in [
            Parameters {
                bits_per_sample: 0,
                ..valid
            },
            Parameters {
                bits_per_sample: 33,
                ..valid
            },
            Parameters {
                block_size: 0,
                ..valid
            },
            Parameters { rsi: 0, ..valid },
        ] {
            assert!(extract_ccsds_data(&[1, 2, 3, 4], invalid, 8, 0, unscaled()).is_err());
        }
        assert!(extract_ccsds_data(&[], valid, 8, 0, unscaled())
            .unwrap()
            .is_empty());
    }
}
