//! Allocation of decoded fields.
//!
//! Grid sizes come from the file, so an impossible size must be an error rather
//! than an abort.

use crate::error::GribberishError;

fn too_large(len: usize) -> GribberishError {
    GribberishError::MessageError(format!("Cannot allocate a field of {len} values"))
}

/// `len` zeros, with room for `capacity` values if that is larger.
///
/// The memory comes from the allocator already zeroed, so for large fields the
/// pages are first touched by the decoder itself rather than by a separate fill.
pub fn try_zeroed(len: usize, capacity: usize) -> Result<Vec<f64>, GribberishError> {
    let capacity = capacity.max(len);
    if capacity == 0 {
        return Ok(Vec::new());
    }
    let layout = std::alloc::Layout::array::<f64>(capacity).map_err(|_| too_large(capacity))?;
    // SAFETY: `layout` has non-zero size and is the layout `Vec<f64>` uses for this
    // capacity, the memory comes from the global allocator, and all-zero bytes are a
    // valid `f64`, so the first `len <= capacity` elements are initialised.
    unsafe {
        let ptr = std::alloc::alloc_zeroed(layout) as *mut f64;
        if ptr.is_null() {
            return Err(too_large(capacity));
        }
        Ok(Vec::from_raw_parts(ptr, len, capacity))
    }
}

/// `len` copies of `value`, with room for `capacity` values if that is larger.
pub fn try_filled(value: f64, len: usize, capacity: usize) -> Result<Vec<f64>, GribberishError> {
    let mut values = try_zeroed(len, capacity)?;
    // Positive zero is already in place; leaving it alone keeps the pages untouched.
    if value.to_bits() != 0 {
        values.fill(value);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_and_fills() {
        assert!(try_zeroed(0, 0).unwrap().is_empty());
        let values = try_zeroed(3, 10).unwrap();
        assert_eq!(values, vec![0.0; 3]);
        assert!(values.capacity() >= 10);
        assert_eq!(try_filled(2.5, 3, 0).unwrap(), vec![2.5; 3]);
        assert!(try_filled(-0.0, 1, 0).unwrap()[0].is_sign_negative());
    }

    #[test]
    fn impossible_sizes_are_errors() {
        assert!(try_zeroed(usize::MAX, 0).is_err());
        assert!(try_zeroed(isize::MAX as usize / 8, 0).is_err());
    }
}
