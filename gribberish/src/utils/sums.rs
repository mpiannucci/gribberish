/// Replace every value with the sum of it, those before it, and `sum`. Returns the last.
/// Sums wrap, so this works for two's complement integers as well.
#[inline(always)]
pub fn accumulate(values: &mut [u32], mut sum: u32) -> u32 {
    // Adding pairs, then pairs of pairs, leaves one dependent addition for each four
    // values instead of four.
    let (chunks, rest) = values.as_chunks_mut::<4>();
    for chunk in chunks {
        let [a, b, c, d] = *chunk;
        let [ab, bc, cd] = [a.wrapping_add(b), b.wrapping_add(c), c.wrapping_add(d)];
        let sums = [a, ab, a.wrapping_add(bc), ab.wrapping_add(cd)];
        *chunk = sums.map(|partial| partial.wrapping_add(sum));
        sum = chunk[3];
    }
    for value in rest {
        sum = sum.wrapping_add(*value);
        *value = sum;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::accumulate;

    #[test]
    fn matches_a_running_sum() {
        for length in 0..20u32 {
            let values: Vec<u32> = (0..length).map(|i| i.wrapping_mul(0x9e37_79b9)).collect();
            let mut sum = 7u32;
            let expected: Vec<u32> = values
                .iter()
                .map(|&value| {
                    sum = sum.wrapping_add(value);
                    sum
                })
                .collect();
            let mut actual = values;
            assert_eq!(accumulate(&mut actual, 7), sum);
            assert_eq!(actual, expected);
        }
    }
}
