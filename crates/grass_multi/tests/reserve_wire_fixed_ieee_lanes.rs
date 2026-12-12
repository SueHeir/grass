use grass_multi::{Wire, WireUnpackError};

#[test]
fn pack_preserves_ieee_bits_in_little_endian_lane_order() {
    let lanes = [
        -0.0,
        f64::from_bits(0x0001_2345_6789_abcd),
        f64::from_bits(0x7ff8_dead_beef_0123),
    ];
    let expected = [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01,
        0x00, 0x23, 0x01, 0xef, 0xbe, 0xad, 0xde, 0xf8, 0x7f,
    ];

    assert_eq!(lanes.pack(), expected);
}

#[test]
fn try_unpack_preserves_nan_payload_and_signed_infinities() {
    let bytes = [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0x7f, 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xfc,
        0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0xff,
    ];

    let lanes = <[f64; 3]>::try_unpack(&bytes).unwrap();
    assert_eq!(
        lanes.map(f64::to_bits),
        [
            0x7ff0_0000_0000_0000,
            0xfffc_ba98_7654_3210,
            0xfff0_0000_0000_0000
        ]
    );
}

#[test]
fn try_unpack_rejects_short_and_long_payloads() {
    for len in [23, 25] {
        let err: WireUnpackError = <[f64; 3]>::try_unpack(&[0; 25][..len]).unwrap_err();
        assert_eq!(err.type_name(), std::any::type_name::<[f64; 3]>());
        assert_eq!(err.payload_len(), len);
        assert_eq!(err.detail(), "expected exactly 24 bytes");
    }
}
