use gribberish::message::read_messages;

// NOAA National Blend of Models, contiguous US on a 2345 × 1597 Lambert conformal grid,
// probability of more than 12.7 mm of precipitable water. Scanning mode 0x50: every second row
// is stored from east to west. Expected values are wgrib2's (`-order we:sn`).
const NBM_CONUS: &[u8] = include_bytes!("../../test-data/nbm-pwat-prob-above.grib2");
const NX: usize = 2345;

#[test]
fn rows_stored_from_east_to_west_are_turned_round() {
    let message = read_messages(NBM_CONUS).next().unwrap();
    assert_eq!(message.grid_dimensions().unwrap(), (1597, NX));

    let data = message.data().unwrap();
    let expected = [
        // (row, column, value), counted from 0: row 801 is one of the reversed rows
        (801, 100, 19.6),
        (801, 600, 0.0),
        (801, 1100, 100.0),
        (801, 1700, 100.0),
        (801, 2200, 98.4),
    ];
    for (row, column, value) in expected {
        let decoded = data[row * NX + column];
        assert!(
            (decoded - value).abs() < 1e-6,
            "row {row}, column {column}: {decoded} != {value}"
        );
    }
}

// One small message for each of the other grids, with the octet of section 3 (counted from 0) that
// holds the scanning mode. All their rows are stored in the same direction.
const MRMS: &[u8] = include_bytes!("../../test-data/mrms_seamlesshsr_subarea.grib2");
const HAWAII: &[u8] = include_bytes!("../../test-data/aqm.t12z.ave_1hr_o3-HI-mercator.grib2");
const ALASKA: &[u8] =
    include_bytes!("../../test-data/aqm.t12z.ave_1hr_o3-AK-polar-stereographic.grib2");
const MESSAGES: [(&[u8], usize); 3] = [(MRMS, 71), (HAWAII, 59), (ALASKA, 64)];

/// Where section 3 (grid definition) starts
fn grid_definition_offset(message: &[u8]) -> usize {
    // section 0 has 16 octets, the others start with their length (4 octets) and number (1 octet)
    let mut section = 16;
    while message[section + 4] != 3 {
        let length: [u8; 4] = message[section..section + 4].try_into().unwrap();
        section += u32::from_be_bytes(length) as usize;
    }
    section
}

/// The values as bits, because missing values are NaN and those are never equal.
fn data(message: &[u8]) -> Vec<u64> {
    let data = read_messages(message).next().unwrap().data().unwrap();
    data.iter().map(|value| value.to_bits()).collect()
}

#[test]
fn only_full_rows_that_are_stored_one_after_another_are_turned_round() {
    for (message, scanning_mode) in MESSAGES {
        let stored = data(message);
        let (_, columns) = read_messages(message)
            .next()
            .unwrap()
            .grid_dimensions()
            .unwrap();
        let mut turned_round = stored.clone();
        for row in turned_round.chunks_exact_mut(columns).skip(1).step_by(2) {
            row.reverse();
        }
        assert!(stored != turned_round);

        let section = grid_definition_offset(message);
        let data_with_flags = |flags: u8| {
            let mut bytes = message.to_vec();
            bytes[section + scanning_mode] |= flags;
            data(&bytes)
        };
        assert!(data_with_flags(0x10) == turned_round);
        // stored column by column, or with shifted or shorter rows
        for flags in [0x30, 0x18, 0x14, 0x12, 0x11, 0x15, 0x19] {
            assert!(data_with_flags(flags) == stored, "flags {flags:#x}");
        }

        // a list with the length of every row
        let mut bytes = message.to_vec();
        bytes[section + scanning_mode] |= 0x10;
        bytes[section + 10] = 2;
        assert!(data(&bytes) == stored);
    }
}

#[test]
fn grid_definition_without_a_scanning_mode() {
    for (message, scanning_mode) in MESSAGES {
        let stored = data(message);
        let section = grid_definition_offset(message);
        let length = message[section + 3] as usize;
        for shorter in [10, 14, 38, scanning_mode] {
            let mut bytes = message.to_vec();
            bytes.drain(section + shorter..section + length);
            bytes[section + 3] = shorter as u8;
            let total = bytes.len() as u64;
            bytes[8..16].copy_from_slice(&total.to_be_bytes());
            assert!(data(&bytes) == stored, "section 3 of {shorter} octets");
        }
    }
}
