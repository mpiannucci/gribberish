//! Big-endian bit unpacking shared by every packed-data decoder.
//!
//! Fields are read by loading the eight bytes that contain them as one `u64` and
//! shifting, rather than bit by bit. Everything here is bounds checked: reads past
//! the end of the input see zeros, and callers check the total payload size up
//! front so that truncated input is reported instead of decoded.

use bitvec::prelude::*;
use std::borrow::Cow;

/// Widest field these readers support, in bits.
pub const MAX_WIDTH: usize = 32;

/// The bytes behind a bit slice, borrowed when it is byte aligned (as section
/// payloads always are).
pub fn bits_to_bytes(bits: &BitSlice<u8, Msb0>) -> Cow<'_, [u8]> {
    match bits.domain() {
        bitvec::domain::Domain::Region {
            head: None,
            body,
            tail: None,
        } => Cow::Borrowed(body),
        _ => {
            let mut owned = bits.to_bitvec();
            owned.force_align();
            owned.set_uninitialized(false);
            Cow::Owned(owned.into_vec())
        }
    }
}

/// Eight bytes starting at `byte` as a big-endian integer, zero-filled past the end.
#[inline(always)]
pub fn load_be_u64(data: &[u8], byte: usize) -> u64 {
    match data.get(byte..).and_then(|rest| rest.first_chunk::<8>()) {
        Some(chunk) => u64::from_be_bytes(*chunk),
        None => load_be_u64_tail(data, byte),
    }
}

#[cold]
#[inline(never)]
fn load_be_u64_tail(data: &[u8], byte: usize) -> u64 {
    let mut chunk = [0u8; 8];
    if let Some(rest) = data.get(byte..) {
        let n = rest.len().min(8);
        chunk[..n].copy_from_slice(&rest[..n]);
    }
    u64::from_be_bytes(chunk)
}

/// Read one `width`-bit field (0 to 32 bits) starting at bit `pos`.
#[inline(always)]
pub fn read_bits(data: &[u8], pos: usize, width: usize) -> u32 {
    debug_assert!(width <= MAX_WIDTH);
    if width == 0 {
        return 0;
    }
    ((load_be_u64(data, pos >> 3) << (pos & 7)) >> (64 - width)) as u32
}

/// Read `out.len()` consecutive `width`-bit fields starting at bit `pos`.
#[inline]
pub fn read_run(data: &[u8], pos: usize, width: usize, out: &mut [u32]) {
    // One load yields at least 57 usable bits after aligning to `pos`. Knowing the
    // common widths at compile time lets each load be split with constant shifts.
    macro_rules! dispatch {
        ($($n:literal: $($w:literal)*;)*) => {
            match width {
                0 => out.fill(0),
                $($($w => read_run_batched::<$n>(data, pos, $w, out),)*)*
                15..=28 => read_run_batched::<2>(data, pos, width, out),
                _ => read_run_batched::<1>(data, pos, width, out),
            }
        };
    }
    dispatch!(
        8: 1 2 3 4 5 6 7;
        4: 8 9 10 11 12 13 14;
    );
}

#[inline(always)]
fn read_run_batched<const N: usize>(data: &[u8], mut pos: usize, width: usize, out: &mut [u32]) {
    let mask = (1u64 << width) - 1;
    let mut batches = out.chunks_exact_mut(N);
    for batch in &mut batches {
        let word = load_be_u64(data, pos >> 3) << (pos & 7);
        for (i, value) in batch.iter_mut().enumerate() {
            *value = ((word >> (64 - (i + 1) * width)) & mask) as u32;
        }
        pos += N * width;
    }
    for value in batches.into_remainder() {
        *value = read_bits(data, pos, width);
        pos += width;
    }
}

/// Unpack fixed-width fields starting at the first bit of `data`, mapping each raw
/// integer through `f`. `width` must be 1 to 32 bits.
#[inline]
pub fn unpack_fixed(data: &[u8], width: usize, out: &mut [f64], f: impl Fn(u32) -> f64 + Copy) {
    macro_rules! dispatch {
        ($($w:literal)*) => {
            match width {
                8 => {
                    for (value, &byte) in out.iter_mut().zip(data) {
                        *value = f(byte as u32);
                    }
                }
                16 => {
                    for (value, bytes) in out.iter_mut().zip(data.as_chunks::<2>().0) {
                        *value = f(u16::from_be_bytes(*bytes) as u32);
                    }
                }
                32 => {
                    for (value, bytes) in out.iter_mut().zip(data.as_chunks::<4>().0) {
                        *value = f(u32::from_be_bytes(*bytes));
                    }
                }
                $($w => unpack_fixed_width::<$w>(data, out, f),)*
                _ => debug_assert!(false, "unsupported field width {width}"),
            }
        };
    }
    dispatch!(1 2 3 4 5 6 7 9 10 11 12 13 14 15 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);
}

/// Eight `W`-bit fields occupy exactly `W` bytes, so with the width known at compile
/// time every load offset and shift in the main loop is a constant.
fn unpack_fixed_width<const W: usize>(data: &[u8], out: &mut [f64], f: impl Fn(u32) -> f64 + Copy) {
    // The last field of a group starts below byte 32 and its load spans 8 bytes.
    const WINDOW: usize = 40;
    let mut start = 0;
    let mut groups = out.as_chunks_mut::<8>().0.iter_mut();
    let mut done = 0;
    while let Some(window) = data.get(start..).and_then(|d| d.first_chunk::<WINDOW>()) {
        let Some(group) = groups.next() else { break };
        for (i, value) in group.iter_mut().enumerate() {
            let bit = i * W;
            let byte = bit >> 3;
            let word = u64::from_be_bytes([
                window[byte],
                window[byte + 1],
                window[byte + 2],
                window[byte + 3],
                window[byte + 4],
                window[byte + 5],
                window[byte + 6],
                window[byte + 7],
            ]);
            *value = f(((word << (bit & 7)) >> (64 - W)) as u32);
        }
        start += W;
        done += 8;
    }
    let mut pos = start * 8;
    for value in &mut out[done..] {
        *value = f(read_bits(data, pos, W));
        pos += W;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Obviously-correct reference reader.
    fn read_slow(data: &[u8], pos: usize, width: usize) -> u32 {
        (pos..pos + width).fold(0u64, |acc, bit| {
            let byte = data.get(bit / 8).copied().unwrap_or(0);
            (acc << 1) | ((byte >> (7 - bit % 8)) & 1) as u64
        }) as u32
    }

    fn noise(len: usize) -> Vec<u8> {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 32) as u8
            })
            .collect()
    }

    #[test]
    fn every_width_offset_and_length_matches_the_reference() {
        let data = noise(300);
        for width in 1..=MAX_WIDTH {
            for len in [0usize, 1, 3, 7, 8, 9, 31, 64, 70] {
                let expected: Vec<f64> = (0..len)
                    .map(|i| read_slow(&data, i * width, width) as f64)
                    .collect();
                // Exactly the bytes needed, so the tail paths run too.
                let exact = &data[..(len * width).div_ceil(8)];
                let mut fixed = vec![-1.0; len];
                unpack_fixed(exact, width, &mut fixed, |v| v as f64);
                assert_eq!(fixed, expected, "fixed width {width} len {len}");

                for pos in 0..9 {
                    let exact = &data[..(pos + len * width).div_ceil(8)];
                    let mut run = vec![u32::MAX; len];
                    read_run(exact, pos, width, &mut run);
                    let expected: Vec<u32> = (0..len)
                        .map(|i| read_slow(&data, pos + i * width, width))
                        .collect();
                    assert_eq!(run, expected, "run width {width} len {len} pos {pos}");
                }
            }
        }
    }

    #[test]
    fn reads_past_the_end_are_zero() {
        assert_eq!(read_bits(&[0xff], 4, 8), 0xf0);
        assert_eq!(read_bits(&[0xff], 800, 32), 0);
        assert_eq!(read_bits(&[], usize::MAX, 32), 0);
    }

    #[test]
    fn unaligned_bit_slices_are_realigned() {
        let data = [0xab, 0xcd, 0xef];
        let bits = data.view_bits::<Msb0>();
        assert!(matches!(bits_to_bytes(bits), Cow::Borrowed(_)));
        assert_eq!(&*bits_to_bytes(&bits[4..20]), &[0xbc, 0xde]);
        assert_eq!(&*bits_to_bytes(&bits[4..18]), &[0xbc, 0xdc]);
        assert!(bits_to_bytes(BitSlice::empty()).is_empty());
    }
}
