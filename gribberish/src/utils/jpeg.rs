use std::ffi::c_void;
use std::ptr::null_mut;

use super::alloc::try_zeroed;
use super::scaling::Scaling;
use crate::error::GribberishError;

// https://github.com/ecmwf/eccodes/blob/develop/src/grib_openjpeg_encoding.c
// https://github.com/leoschwarz/jpeg2000-rust/blob/master/src/decode/mod.rs

/// The code stream being decoded, and how much of it OpenJPEG has consumed.
/// `offset` never exceeds the length of `input`.
struct Input<'a> {
    input: &'a [u8],
    offset: usize,
}

impl Input<'_> {
    fn remaining(&self) -> &[u8] {
        self.input.get(self.offset..).unwrap_or_default()
    }
}

// OpenJPEG calls these from C, where a Rust panic would abort the process, so they must
// not be able to panic. `user_data` is the `Input` registered in `extract_jpeg_data`.

/// Copy up to `len` bytes into `buffer`, returning how many, or -1 at the end.
unsafe extern "C" fn read(buffer: *mut c_void, len: usize, user_data: *mut c_void) -> usize {
    const END_OF_STREAM: usize = usize::MAX;
    if buffer.is_null() || user_data.is_null() {
        return END_OF_STREAM;
    }
    let input = &mut *(user_data as *mut Input);
    let remaining = input.remaining();
    let count = remaining.len().min(len);
    if count == 0 {
        return END_OF_STREAM;
    }
    std::ptr::copy_nonoverlapping(remaining.as_ptr(), buffer as *mut u8, count);
    input.offset += count;
    count
}

/// Skip up to `len` bytes, returning how many, or -1 at the end.
unsafe extern "C" fn skip(len: i64, user_data: *mut c_void) -> i64 {
    if user_data.is_null() {
        return -1;
    }
    let input = &mut *(user_data as *mut Input);
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    let count = input.remaining().len().min(len);
    if count == 0 && len != 0 {
        return -1;
    }
    input.offset += count;
    count as i64
}

/// Move to an absolute position, returning whether it exists.
unsafe extern "C" fn seek(position: i64, user_data: *mut c_void) -> i32 {
    if user_data.is_null() {
        return 0;
    }
    let input = &mut *(user_data as *mut Input);
    match usize::try_from(position) {
        Ok(position) if position <= input.input.len() => {
            input.offset = position;
            1
        }
        _ => 0,
    }
}

// RAII guards so each openjpeg resource is freed on every exit path, including
// the early returns below. This makes a missing destroy (the bug these wrap)
// impossible to reintroduce. All three opj_*_destroy functions are null-safe,
// so dropping a guard around a null pointer (e.g. the image before the header
// is read, or a failed create) is fine.
struct OpjCodec(*mut openjpeg_sys::opj_codec_t);
impl Drop for OpjCodec {
    fn drop(&mut self) {
        unsafe { openjpeg_sys::opj_destroy_codec(self.0) }
    }
}

struct OpjStream(*mut openjpeg_sys::opj_stream_t);
impl Drop for OpjStream {
    fn drop(&mut self) {
        unsafe { openjpeg_sys::opj_stream_destroy(self.0) }
    }
}

struct OpjImage(*mut openjpeg_sys::opj_image);
impl Drop for OpjImage {
    fn drop(&mut self) {
        unsafe { openjpeg_sys::opj_image_destroy(self.0) }
    }
}

impl OpjImage {
    /// The only component of a greyscale image.
    fn component(&self) -> Result<&openjpeg_sys::opj_image_comp, GribberishError> {
        // SAFETY: OpenJPEG hands out either null or a valid image, whose `comps` is null
        // or an array of `numcomps`. The borrow keeps the image alive.
        unsafe {
            let image = self.0.as_ref().ok_or_else(|| error("no image"))?;
            if image.numcomps != 1 {
                return Err(error("expected a greyscale image"));
            }
            image.comps.as_ref().ok_or_else(|| error("no components"))
        }
    }
}

fn error(message: &str) -> GribberishError {
    GribberishError::JpegError(message.into())
}

/// Decode a JPEG2000 code stream and scale its samples. The image may not have more than
/// `max_points` pixels. The result has room for `capacity` values.
pub fn extract_jpeg_data(
    raw_data: &[u8],
    max_points: usize,
    capacity: usize,
    scaling: Scaling,
) -> Result<Vec<f64>, GribberishError> {
    // Declared before the stream that points to it, so it is dropped after.
    let mut input = Input {
        input: raw_data,
        offset: 0,
    };

    // SAFETY: every pointer passed to OpenJPEG is checked for null and stays valid until
    // the guard owning it is dropped, and `input` outlives the stream.
    unsafe {
        let mut parameters: openjpeg_sys::opj_dparameters_t = std::mem::zeroed();
        openjpeg_sys::opj_set_default_decoder_parameters(&mut parameters);
        let codec = OpjCodec(openjpeg_sys::opj_create_decompress(
            openjpeg_sys::CODEC_FORMAT::OPJ_CODEC_J2K,
        ));
        if codec.0.is_null() || openjpeg_sys::opj_setup_decoder(codec.0, &mut parameters) != 1 {
            return Err(error("Failed to set up the JPEG decoder"));
        }

        let stream = OpjStream(openjpeg_sys::opj_stream_default_create(1));
        if stream.0.is_null() {
            return Err(error("Failed to create the JPEG byte stream"));
        }
        openjpeg_sys::opj_stream_set_read_function(stream.0, Some(read));
        openjpeg_sys::opj_stream_set_skip_function(stream.0, Some(skip));
        openjpeg_sys::opj_stream_set_seek_function(stream.0, Some(seek));
        openjpeg_sys::opj_stream_set_user_data_length(stream.0, raw_data.len() as u64);
        openjpeg_sys::opj_stream_set_user_data(
            stream.0,
            &mut input as *mut Input as *mut c_void,
            None,
        );

        let mut image = OpjImage(null_mut());
        if openjpeg_sys::opj_read_header(stream.0, codec.0, &mut image.0) != 1 {
            return Err(error("Failed to decode JPEG byte stream header"));
        }

        // A few hundred bytes can describe a huge image, so check it against the size
        // of the field before OpenJPEG allocates room for it.
        let header = image.component()?;
        let points = (header.w as usize).saturating_mul(header.h as usize);
        if points > max_points {
            return Err(GribberishError::JpegError(format!(
                "{}x{} image for a field of {max_points} points",
                header.w, header.h
            )));
        }

        if openjpeg_sys::opj_decode(codec.0, stream.0, image.0) != 1 {
            return Err(error("Failed to decode JPEG byte stream"));
        }

        let component = image.component()?;
        let points = (component.w as usize).saturating_mul(component.h as usize);
        if points == 0 || points > max_points || component.data.is_null() {
            return Err(error("Unknown failure extracting JPEG data"));
        }
        // OpenJPEG allocates `w * h` samples for each decoded component.
        let samples = std::slice::from_raw_parts(component.data, points);
        let mask = u32::MAX >> 32u32.saturating_sub(component.prec).min(31);

        let mut values = try_zeroed(points, capacity)?;
        for (value, &sample) in values.iter_mut().zip(samples) {
            *value = scaling.apply((sample as u32 & mask) as f64);
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_callbacks_stay_in_bounds() {
        let data = [1u8, 2, 3, 4, 5];
        let mut input = Input {
            input: &data,
            offset: 0,
        };
        let user_data = &mut input as *mut Input as *mut c_void;
        let mut buffer = [0u8; 8];
        let target = buffer.as_mut_ptr() as *mut c_void;
        unsafe {
            assert_eq!(read(target, 2, user_data), 2);
            assert_eq!(skip(2, user_data), 2);
            assert_eq!(skip(-1, user_data), -1);
            assert_eq!(read(target, 8, user_data), 1);
            assert_eq!(buffer[..2], [5, 2]);
            assert_eq!(read(target, 8, user_data), usize::MAX);
            assert_eq!(skip(1, user_data), -1);
            assert_eq!(seek(6, user_data), 0);
            assert_eq!(seek(-1, user_data), 0);
            assert_eq!(seek(4, user_data), 1);
            assert_eq!(skip(100, user_data), 1);
            assert_eq!(read(target, 1, null_mut()), usize::MAX);
        }
    }

    #[test]
    fn garbage_is_an_error() {
        let scaling = Scaling::new(0, 0, 0.0);
        for data in [&[][..], &[0xff, 0x4f], &[0u8; 64]] {
            assert!(extract_jpeg_data(data, 100, 0, scaling).is_err());
        }
    }
}
