pub(super) fn tuid_to_hex(tuid: &[std::ffi::c_char; 16]) -> String {
    tuid.iter()
        .map(|&b| format!("{:02X}", b as u8))
        .collect()
}

pub fn hex_to_tuid(hex: &str) -> Option<[std::ffi::c_char; 16]> {
    if hex.len() != 32 {
        return None;
    }
    let mut tuid = [0 as std::ffi::c_char; 16];
    for i in 0..16 {
        let byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
        tuid[i] = byte as std::ffi::c_char;
    }
    Some(tuid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_to_tuid_valid() {
        let hex = "0123456789ABCDEF0123456789ABCDEF";
        let tuid = hex_to_tuid(hex).expect("valid 32-char hex should parse");
        assert_eq!(tuid.len(), 16);
        assert_eq!(tuid[0] as u8, 0x01);
        assert_eq!(tuid[1] as u8, 0x23);
        assert_eq!(tuid[15] as u8, 0xEF);
    }

    #[test]
    fn hex_to_tuid_roundtrip() {
        let hex = "DEADBEEF01234567CAFEBABE89ABCDEF";
        let tuid = hex_to_tuid(hex).unwrap();
        let back = tuid_to_hex(&tuid);
        assert_eq!(back, hex);
    }

    #[test]
    fn hex_to_tuid_lowercase() {
        let hex = "deadbeef01234567cafebabe89abcdef";
        let tuid = hex_to_tuid(hex).unwrap();
        let back = tuid_to_hex(&tuid);
        assert_eq!(back, hex.to_uppercase());
    }

    #[test]
    fn hex_to_tuid_wrong_length() {
        assert!(hex_to_tuid("").is_none());
        assert!(hex_to_tuid("0123456789ABCDEF").is_none());
        assert!(hex_to_tuid("0123456789ABCDEF0123456789ABCDEF00").is_none());
    }

    #[test]
    fn hex_to_tuid_invalid_hex_chars() {
        assert!(hex_to_tuid("ZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZZ").is_none());
        assert!(hex_to_tuid("0123456789ABCDEF0123456789ABCDEG").is_none());
    }

    #[test]
    fn tuid_to_hex_all_zeros() {
        let tuid = [0 as std::ffi::c_char; 16];
        assert_eq!(tuid_to_hex(&tuid), "00000000000000000000000000000000");
    }

    #[test]
    fn tuid_to_hex_all_ff() {
        let tuid = [0xFF_u8 as std::ffi::c_char; 16];
        assert_eq!(tuid_to_hex(&tuid), "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF");
    }
}
