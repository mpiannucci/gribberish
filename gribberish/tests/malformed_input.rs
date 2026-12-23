//! GRIB files usually come from somewhere else, so whatever their bytes are, reading them
//! has to end in values or an error: never a panic, an endless loop, or work out of all
//! proportion to the size of the file.

use std::convert::TryFrom;
use std::time::{Duration, Instant};

use gribberish::index::parse_index;
use gribberish::message::{read_message, read_messages, scan_messages, Message};
use gribberish::message_metadata::{scan_message_metadata, MessageMetadata};

const SIMPLE: &str = "aqm.t12z.max_1hr_pm25-PDMAX1.grib2";
const COMPLEX: &str = "aqm.t12z.ave_1hr_o3-HI-mercator.grib2";
const CONSTANT: &str = "20260915-12-sprd-f01-63.grib2";
const LAT_LNG: &str = "gfs.t18z.pgrb2.0p25.f186-RH.grib2";
const PNG: &str = "mrms_qpe01h_png8_subarea.grib2";
const JPEG: &str = "multi_1.at_10m.t12z.f147.grib2";
const GRIB1: &str = "ecmwf_soil_8vars_tiny.grib1";

/// The first message of a file in `test-data`.
fn fixture(name: &str) -> Vec<u8> {
    let mut data = std::fs::read(format!("../test-data/{name}")).unwrap();
    let length = read_message(&data, 0).unwrap().len();
    data.truncate(length);
    data
}

/// Where GRIB2 section `number` starts.
fn section(message: &[u8], number: u8) -> usize {
    let mut offset = 16;
    while message[offset + 4] != number {
        offset += u32::from_be_bytes(message[offset..offset + 4].try_into().unwrap()) as usize;
    }
    offset
}

/// Overwrites part of a section. `octet` counts from one, as the GRIB2 tables do.
fn patch(message: &mut [u8], number: u8, octet: usize, bytes: &[u8]) {
    let start = section(message, number) + octet - 1;
    message[start..start + bytes.len()].copy_from_slice(bytes);
}

fn data(message: &[u8]) -> Result<Vec<f64>, String> {
    read_message(message, 0)
        .ok_or("not a message")?
        .data()
        .map_err(|e| e.to_string())
}

#[test]
fn a_message_of_length_zero_does_not_repeat_forever() {
    let mut message = fixture(CONSTANT);
    message[8..16].fill(0);
    message.extend(fixture(CONSTANT));

    assert!(read_message(&message, 0).is_none());
    assert_eq!(read_messages(&message).count(), 1);
    assert_eq!(scan_messages(&message).len(), 1);
}

#[test]
fn bad_section_lengths_are_errors() {
    for length in [0u32, 4, 5, u32::MAX] {
        for number in [1, 3, 4, 5, 6, 7] {
            let mut message = fixture(CONSTANT);
            patch(&mut message, number, 1, &length.to_be_bytes());
            let _ = scan_message_metadata(&message);
            if (number, length) != (7, 5) {
                assert!(data(&message).is_err(), "section {number} length {length}");
            }
        }
    }
}

#[test]
fn a_message_does_not_borrow_sections_from_the_next_one() {
    let whole = fixture(CONSTANT);
    // Stop the first message before its data section.
    let mut messages = whole[..section(&whole, 7)].to_vec();
    let length = messages.len() as u64;
    messages[8..16].copy_from_slice(&length.to_be_bytes());
    messages.extend(&whole);

    assert!(data(&messages).is_err());
}

#[test]
fn truncated_data_is_an_error_rather_than_made_up_values() {
    for name in [SIMPLE, COMPLEX] {
        let message = fixture(name);
        assert!(data(&message).is_ok());

        let start = section(&message, 7);
        let length = (message.len() - 4 - start) / 2;
        let mut short = message[..start + length].to_vec();
        short.extend(b"7777");
        patch(&mut short, 7, 1, &(length as u32).to_be_bytes());
        let total = short.len() as u64;
        short[8..16].copy_from_slice(&total.to_be_bytes());
        assert!(data(&short).is_err(), "{name}");
    }

    let message = fixture(GRIB1);
    for length in 8..message.len() {
        let _ = data(&message[..length]);
    }
}

#[test]
fn dates_that_do_not_exist_are_errors() {
    let mut message = fixture(CONSTANT);
    patch(&mut message, 1, 15, &[13, 32, 25, 61, 61]);

    let parsed = read_message(&message, 0).unwrap();
    assert!(parsed.reference_date().is_err());
    assert!(MessageMetadata::try_from(&parsed).is_err());
    assert!(scan_message_metadata(&message).is_empty());
}

/// Groups of no values with descriptors of no bits take up no space.
#[test]
fn groups_must_be_in_proportion_to_the_values() {
    let mut message = fixture(CONSTANT);
    patch(&mut message, 5, 32, &4_000_000_000u32.to_be_bytes());

    let start = Instant::now();
    assert!(data(&message).is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn huge_grids_can_be_recognised_without_decoding_them() {
    let mut message = fixture(LAT_LNG);
    patch(&mut message, 3, 7, &u32::MAX.to_be_bytes());
    let parsed = read_message(&message, 0).unwrap();
    assert_eq!(parsed.grid_point_count().unwrap(), u32::MAX as usize);

    // More points than the message has room to count.
    for name in [LAT_LNG, COMPLEX, CONSTANT] {
        let mut message = fixture(name);
        patch(&mut message, 3, 31, &[0x7f; 8]);
        let parsed = read_message(&message, 0).unwrap();
        assert!(parsed.latlng_projector().is_err(), "{name}");
    }
}

/// A reduced grid has a different number of points on each parallel.
#[test]
fn a_reduced_grid_has_no_longitude_axis() {
    let mut message = fixture(LAT_LNG);
    patch(&mut message, 3, 31, &u32::MAX.to_be_bytes());

    let metadata = MessageMetadata::try_from(&read_message(&message, 0).unwrap()).unwrap();
    let (latitudes, longitudes) = metadata.latlng();
    assert_eq!((latitudes.len(), longitudes.len()), (721, 0));
}

#[test]
fn coordinate_lengths_match_the_coordinates() {
    for name in [LAT_LNG, COMPLEX, GRIB1] {
        let message = fixture(name);
        let message = read_message(&message, 0).unwrap();
        let projector = message.latlng_projector().unwrap();
        let (latitudes, longitudes) = projector.lat_lng();
        assert_eq!(
            projector.lat_lng_lengths(),
            (latitudes.len(), longitudes.len())
        );
        assert_eq!(
            message.grid_point_count().unwrap(),
            message.data().unwrap().len()
        );
    }
}

#[test]
fn images_larger_than_the_grid_are_errors() {
    for name in [PNG, JPEG] {
        let mut message = fixture(name);
        assert!(data(&message).is_ok(), "{name}");
        // No bitmap, so that the image alone decides.
        patch(&mut message, 6, 6, &[255]);
        patch(&mut message, 3, 7, &10u32.to_be_bytes());
        patch(&mut message, 5, 6, &10u32.to_be_bytes());
        assert!(data(&message).is_err(), "{name}");
    }
}

#[test]
fn index_lengths_take_linear_time() {
    // Every offset is below the last, so no entry has a later one to end at.
    let count = 200_000u64;
    let index: String = (0..count)
        .map(|i| format!("{}:{}:d=2026010100:TMP:surface:anl:\n", i + 1, count - i))
        .collect();

    let start = Instant::now();
    let entries = parse_index(&index, Some(count + 10)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(entries[0].length, Some(10));
    assert_eq!(entries.last().unwrap().length, Some(count + 9));
}

#[test]
fn index_lengths_reach_to_the_next_message() {
    let index = "1:0:d=2026010100:A:::\n2.1:50:d=2026010100:B:::\n2.2:50:d=2026010100:C:::\n\
                 3:20:d=2026010100:D:::\n4:90:d=2026010100:E:::\n";
    let lengths: Vec<_> = parse_index(index, None)
        .unwrap()
        .iter()
        .map(|e| e.length)
        .collect();
    assert_eq!(lengths, [Some(50), Some(40), Some(40), Some(70), None]);
}

/// Everything the bindings do with a message. Leaves out what is meant to take a long
/// time: a valid message can describe a constant field of billions of points.
fn read_everything(bytes: &[u8]) {
    const MANY: usize = 200_000;
    for message in read_messages(bytes).take(4) {
        let _ = MessageMetadata::try_from(&message);
        let _ = message.key();
        let _ = message.has_bitmap();
        let _ = message.section_count();
        if message.grid_point_count().is_ok_and(|n| n <= MANY)
            && message.data_point_count().is_ok_and(|n| n <= MANY)
        {
            let _ = message.data();
        }
        if let Ok(projector) = message.latlng_projector() {
            let (latitudes, longitudes) = projector.lat_lng_lengths();
            if latitudes.max(longitudes) <= MANY {
                let _ = projector.lat_lng_adjusted(true, true);
            }
        }
    }
    let _ = scan_messages(bytes);
}

#[test]
fn random_corruption_never_panics() {
    let seeds: Vec<Vec<u8>> = [CONSTANT, LAT_LNG, COMPLEX, PNG, GRIB1]
        .into_iter()
        .chain([
            "s2s-pdt9-pdt10-pdt12.grib2",
            "s2s-pdt12-pdt107-anomaly.grib2",
            "mrms_seamlesshsr_subarea.grib2",
            "rrfs.t12z.f084-PEVAP-complex-descriptors-tiny.grib2",
            "20260915-12-prob-f01-22.grib2",
        ])
        .map(fixture)
        .collect();

    // xorshift64, with a fixed seed so that a failure can be repeated
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };

    for case in 0..5000 {
        let mut bytes = seeds[case % seeds.len()].clone();
        for _ in 0..=random(3) {
            // Mostly the headers, where the lengths and counts are.
            let span = if random(4) == 0 {
                bytes.len()
            } else {
                bytes.len().min(260)
            };
            let index = random(span);
            bytes[index] = match random(4) {
                0 => 0,
                1 => 255,
                2 => bytes[index] ^ (1 << random(8)),
                _ => random(256) as u8,
            };
        }
        if random(6) == 0 {
            bytes.truncate(random(bytes.len()));
        }
        read_everything(&bytes);
    }
}

#[test]
fn every_truncation_of_a_message_is_handled() {
    for name in [CONSTANT, LAT_LNG, GRIB1] {
        let message = fixture(name);
        for length in 0..message.len().min(400) {
            let _ = Message::from_data(&message[..length], 0).map(|m| m.key());
            let _ = scan_message_metadata(&message[..length]);
        }
    }
}
