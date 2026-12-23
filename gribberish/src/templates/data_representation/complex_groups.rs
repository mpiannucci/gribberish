//! Group descriptors shared by complex packing with (5.3) and without (5.2) spatial
//! differencing.

use super::tables::MissingValueManagement;
use crate::error::GribberishError;
use crate::utils::bits::{read_bits, MAX_WIDTH};

/// Section 5 fields that describe the groups.
pub(super) struct GroupHeader {
    pub group_count: usize,
    pub reference_bits: usize,
    pub width_reference: usize,
    pub width_bits: usize,
    pub length_reference: usize,
    pub length_increment: usize,
    pub last_length: usize,
    pub length_bits: usize,
}

/// One group: `length` values of `width` bits starting at bit `position`.
pub(super) struct Group {
    pub reference: u32,
    pub width: usize,
    pub length: usize,
    pub position: usize,
}

/// Iterates over groups whose descriptors and packed values all lie inside the payload.
pub(super) struct Groups<'a> {
    data: &'a [u8],
    header: GroupHeader,
    references: usize,
    widths: usize,
    lengths: usize,
    position: usize,
    index: usize,
}

fn invalid(message: impl Into<String>) -> GribberishError {
    GribberishError::DataRepresentationTemplateError(message.into())
}

impl<'a> Groups<'a> {
    /// `start` is the bit offset of the group references within `data`.
    pub fn new(data: &'a [u8], start: usize, header: GroupHeader) -> Result<Self, GribberishError> {
        if [header.reference_bits, header.width_bits, header.length_bits]
            .iter()
            .any(|&bits| bits > MAX_WIDTH)
        {
            return Err(invalid("Complex packing descriptor wider than 32 bits"));
        }

        // Each descriptor array is padded to a whole octet. The group count comes from
        // the file, so add the sizes up without letting them wrap.
        let array_bits =
            |bits: usize| (header.group_count as u64 * bits as u64).next_multiple_of(8);
        let references = start as u64;
        let widths = references + array_bits(header.reference_bits);
        let lengths = widths + array_bits(header.width_bits);
        let position = lengths + array_bits(header.length_bits);
        if position > data.len() as u64 * 8 {
            return Err(invalid(
                "Complex packing group descriptors run past the end of the data section",
            ));
        }
        // Bit positions are `usize`, which only matters on 32-bit targets.
        if data.len() > usize::MAX / 16 {
            return Err(invalid("Data section too large"));
        }
        let [references, widths, lengths, position] =
            [references, widths, lengths, position].map(|bits| bits as usize);

        Ok(Groups {
            data,
            header,
            references,
            widths,
            lengths,
            position,
            index: 0,
        })
    }

    /// The number of values in all groups together, or an error if that is more than
    /// the `expected` number of points. Checked before decoding because the lengths of
    /// zero-width groups are not limited by the size of the payload.
    pub fn value_count(&self, expected: usize) -> Result<usize, GribberishError> {
        // Neither are empty groups with zero-width descriptors, of which a message without
        // any payload could otherwise claim billions.
        if self.header.group_count > expected.max(self.data.len() * 8) {
            return Err(invalid(format!(
                "{} complex packing groups for {expected} values",
                self.header.group_count
            )));
        }
        let mut total = 0usize;
        for index in 0..self.header.group_count {
            total = total.saturating_add(self.length(index));
            if total > expected {
                return Err(invalid(format!(
                    "Complex packing groups hold more than the expected {expected} values"
                )));
            }
        }
        Ok(total)
    }

    #[inline]
    fn length(&self, index: usize) -> usize {
        let header = &self.header;
        // The last group uses its explicit length, not the scaled descriptor.
        if index + 1 == header.group_count {
            return header.last_length;
        }
        let scaled = read_bits(
            self.data,
            self.lengths + index * header.length_bits,
            header.length_bits,
        ) as usize;
        scaled
            .saturating_mul(header.length_increment)
            .saturating_add(header.length_reference)
    }

    #[inline]
    pub fn next_group(&mut self) -> Result<Option<Group>, GribberishError> {
        let header = &self.header;
        let index = self.index;
        if index == header.group_count {
            return Ok(None);
        }
        let group = Group {
            reference: read_bits(
                self.data,
                self.references + index * header.reference_bits,
                header.reference_bits,
            ),
            width: header.width_reference
                + read_bits(
                    self.data,
                    self.widths + index * header.width_bits,
                    header.width_bits,
                ) as usize,
            length: self.length(index),
            position: self.position,
        };
        if group.width > MAX_WIDTH {
            return Err(invalid(format!(
                "Unsupported complex packing group width of {} bits",
                group.width
            )));
        }
        let end = group
            .position
            .saturating_add(group.width.saturating_mul(group.length));
        if end.div_ceil(8) > self.data.len() {
            return Err(invalid(
                "Complex packing group runs past the end of the data section",
            ));
        }
        self.position = end;
        self.index += 1;
        Ok(Some(group))
    }
}

/// Missing-value handling (GRIB2 92.9.4 and template 5.2 note 10): when missing-value
/// management is active, a field with every bit set is a missing value, and all ones
/// minus one marks a secondary missing value. A group of width 0 carries the pattern in
/// its reference instead, in which case the whole group is missing.
#[derive(Clone, Copy)]
pub(super) struct MissingMarkers {
    primary: bool,
    secondary: bool,
}

impl MissingMarkers {
    pub fn new(management: MissingValueManagement) -> Self {
        MissingMarkers {
            primary: management != MissingValueManagement::NoMissingValues,
            secondary: management == MissingValueManagement::IncludesMissingPrimarySecondary,
        }
    }

    pub fn any(self) -> bool {
        self.primary
    }

    /// The smallest packed value of `width` bits (at least one) that means missing. The
    /// markers are the largest values there are, so everything from here up does.
    #[inline(always)]
    pub fn threshold(self, width: usize) -> u32 {
        (u32::MAX >> (32 - width)) - self.secondary as u32
    }

    #[inline(always)]
    pub fn is_missing(self, value: u32, field_bits: usize) -> bool {
        let all_ones = if field_bits == 0 {
            0
        } else {
            u32::MAX >> (32 - field_bits)
        };
        (self.primary && value == all_ones)
            || (self.secondary && field_bits != 0 && value == all_ones - 1)
    }
}
