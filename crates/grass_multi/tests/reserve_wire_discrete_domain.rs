use grass_multi::Wire;

#[test]
fn bool_accepts_only_zero_and_one() {
    assert_eq!(bool::try_unpack(&[0]), Ok(false));
    assert_eq!(bool::try_unpack(&[1]), Ok(true));

    for byte in 2..=u8::MAX {
        let err = bool::try_unpack(&[byte]).unwrap_err();
        assert_eq!(err.type_name(), "bool", "byte {byte:#04x}");
        assert_eq!(err.payload_len(), 1, "byte {byte:#04x}");
    }
}

#[test]
fn little_endian_high_bit_frame_as_i32_and_u32() {
    let frame = [0x99, 0xba, 0xdc, 0xfe];
    assert_eq!((-0x0123_4567_i32).pack(), frame);
    assert_eq!(i32::try_unpack(&frame), Ok(-0x0123_4567));
    assert_eq!(u32::try_unpack(&frame), Ok(0xfedc_ba99));
}

#[test]
fn little_endian_high_bit_frame_as_i64_and_u64() {
    let frame = [0x11, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe];
    assert_eq!((-0x0123_4567_89ab_cdef_i64).pack(), frame);
    assert_eq!(i64::try_unpack(&frame), Ok(-0x0123_4567_89ab_cdef));
    assert_eq!(u64::try_unpack(&frame), Ok(0xfedc_ba98_7654_3211));
}
