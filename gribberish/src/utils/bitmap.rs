//! Spreading packed values over the grid points a bitmap marks as present.

/// The number of grid points `bitmap` marks as present, out of the first `points`.
pub fn count_present(bitmap: &[u8], points: usize) -> usize {
    let whole = (points / 8).min(bitmap.len());
    let (words, rest) = bitmap[..whole].as_chunks::<8>();
    let mut present: usize = words
        .iter()
        .map(|&word| u64::from_ne_bytes(word).count_ones() as usize)
        .sum();
    present += rest.iter().map(|b| b.count_ones() as usize).sum::<usize>();
    if !points.is_multiple_of(8) {
        if let Some(&last) = bitmap.get(points / 8) {
            present += (last & !(0xff >> (points % 8))).count_ones() as usize;
        }
    }
    present
}

/// Spread the first `present` of `values` over `points` grid points, one for each set bit
/// of `bitmap` in turn, leaving NaN everywhere else.
///
/// `present` must be [`count_present`] of the same bitmap and at most `values.len()`.
/// `bitmap` must have a bit for every point.
pub fn expand(values: &mut Vec<f64>, bitmap: &[u8], points: usize, present: usize) {
    debug_assert_eq!(present, count_present(bitmap, points));
    values.reserve_exact(points.saturating_sub(values.len()));
    values.resize(points.max(present), 0.0);

    // Work in place from the back. Point `i` takes packed value `source`, the number of
    // set bits before it, so `source <= i` and that slot has not been overwritten yet.
    let mut source = present;
    let mut end = points;
    while end > 0 {
        let start = (end - 1) / 8 * 8;
        let byte = bitmap[start / 8];
        let count = end - start;
        if byte == 0 {
            values[start..end].fill(f64::NAN);
        } else if byte == 0xff {
            if source == end {
                // Everything before this is present as well, so it is already in place.
                break;
            }
            values.copy_within(source - count..source, start);
            source -= count;
        } else {
            for i in (0..count).rev() {
                values[start + i] = if byte & (0x80 >> i) != 0 {
                    source -= 1;
                    values[source]
                } else {
                    f64::NAN
                };
            }
        }
        end = start;
    }
    values.truncate(points);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_point_by_point_expansion() {
        let patterns: [&[u8]; 6] = [
            &[0xff, 0xff, 0xff, 0x00, 0xff, 0xa5, 0x01, 0x80, 0xff, 0xff],
            &[0xff; 10],
            &[0x00; 10],
            &[0x00, 0xff, 0x00, 0xff, 0xff, 0xff, 0x7f, 0xfe, 0x3c, 0x00],
            &[0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0x01],
            &[0x5a; 10],
        ];
        for bitmap in patterns {
            for points in 0..=80 {
                let bit = |i: usize| bitmap[i / 8] & (0x80 >> (i % 8)) != 0;
                let present = count_present(bitmap, points);
                assert_eq!(present, (0..points).filter(|&i| bit(i)).count());

                // Surplus packed values are ignored.
                for surplus in [0, 3, 90] {
                    let mut values: Vec<f64> = (0..present + surplus).map(|v| v as f64).collect();
                    expand(&mut values, bitmap, points, present);
                    let mut next = 0.0;
                    assert_eq!(values.len(), points);
                    for (i, value) in values.into_iter().enumerate() {
                        if bit(i) {
                            assert_eq!(value, next, "point {i} of {points}");
                            next += 1.0;
                        } else {
                            assert!(value.is_nan(), "point {i} of {points}");
                        }
                    }
                }
            }
        }
    }
}
