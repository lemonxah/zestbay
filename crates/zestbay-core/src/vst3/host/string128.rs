pub(super) fn read_string128(buf: &[u16]) -> String {
    let chars: Vec<u16> = buf.iter().take_while(|&&c| c != 0).copied().collect();
    String::from_utf16(&chars).unwrap_or_else(|_| "?".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_string128_basic() {
        let mut buf = [0u16; 128];
        for (i, ch) in "Gain".encode_utf16().enumerate() {
            buf[i] = ch;
        }
        assert_eq!(read_string128(&buf), "Gain");
    }

    #[test]
    fn read_string128_empty() {
        let buf = [0u16; 128];
        assert_eq!(read_string128(&buf), "");
    }

    #[test]
    fn read_string128_full_buffer() {
        let mut buf = [0u16; 128];
        let text = "A".repeat(127);
        for (i, ch) in text.encode_utf16().enumerate() {
            buf[i] = ch;
        }
        buf[127] = 0;
        assert_eq!(read_string128(&buf), text);
    }

    #[test]
    fn read_string128_unicode() {
        let mut buf = [0u16; 128];
        for (i, ch) in "Über".encode_utf16().enumerate() {
            buf[i] = ch;
        }
        assert_eq!(read_string128(&buf), "Über");
    }
}
