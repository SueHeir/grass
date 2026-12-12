use grass_multi::{Wire, WireUnpackError};
use std::any::type_name;

fn frame(count: u32, words: &[u64]) -> Vec<u8> {
    let mut bytes = count.to_le_bytes().to_vec();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

fn assert_rejected(bytes: &[u8], detail: &str) {
    let error: WireUnpackError = Vec::<f64>::try_unpack(bytes).unwrap_err();
    assert_eq!(error.type_name(), type_name::<Vec<f64>>());
    assert_eq!(error.payload_len(), bytes.len());
    assert_eq!(error.detail(), detail);
}

#[test]
fn zero_count_requires_an_empty_body() {
    let empty = frame(0, &[]);
    assert!(Vec::<f64>::try_unpack(&empty).unwrap().is_empty());
    assert_eq!(Vec::<f64>::new().pack(), empty);
    assert_rejected(
        &frame(0, &[0]),
        "length header declares 0 f64 values (4 bytes total)",
    );
}

#[test]
fn incomplete_and_maximum_counts_are_rejected_with_short_input() {
    let bytes = frame(u32::MAX, &[0]);
    for len in 0..4 {
        assert_rejected(&bytes[..len], "expected 4 byte little-endian length header");
    }
    let detail = if usize::BITS == 32 {
        "length header overflows usize"
    } else {
        "length header declares 4294967295 f64 values (34359738364 bytes total)"
    };
    assert_rejected(&bytes, detail);
}

#[test]
fn declared_count_rejects_partial_and_whole_value_mismatches() {
    let bytes = frame(2, &[1, 2, 3]);
    for len in [12, 19, 21, 28] {
        assert_rejected(
            &bytes[..len],
            "length header declares 2 f64 values (20 bytes total)",
        );
    }
}

#[test]
fn little_endian_frame_preserves_special_value_bits() {
    let bits = [
        0x0000_0000_0000_0000,
        0x8000_0000_0000_0000,
        0x7ff0_0000_0000_0000,
        0xfff0_0000_0000_0000,
        0x7ff8_0123_4567_89ab,
        0xfff8_fedc_ba98_7654,
    ];
    let bytes = frame(6, &bits);
    assert_eq!(bits.map(f64::from_bits).to_vec().pack(), bytes);
    let decoded = Vec::<f64>::try_unpack(&bytes).unwrap();
    assert_eq!(
        decoded.into_iter().map(f64::to_bits).collect::<Vec<_>>(),
        bits
    );
}
