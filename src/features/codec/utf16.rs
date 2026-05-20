//! UTF-16 encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};

/// UTF-16 codec
///
/// Encodes: Converts UTF-8 string to UTF-16 hex representation
/// Decodes: Converts UTF-16 hex representation back to UTF-8 string
#[derive(Debug, Clone, Copy)]
pub struct Utf16Codec;

impl Codec for Utf16Codec {
    fn name(&self) -> &str {
        "UTF-16"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let encoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let mut encoded_line = String::new();
                for c in line.chars() {
                    let codepoint = c as u32;
                    if codepoint <= 0xFFFF {
                        // BMP character - single code unit
                        encoded_line.push_str(&format!("{:04X}", codepoint));
                    } else {
                        // Supplementary plane - surrogate pair
                        let codepoint = codepoint - 0x10000;
                        let high_surrogate = 0xD800 + ((codepoint >> 10) & 0x3FF);
                        let low_surrogate = 0xDC00 + (codepoint & 0x3FF);
                        // Add space between high and low surrogate
                        encoded_line.push_str(&format!("{:04X} {:04X}", high_surrogate, low_surrogate));
                    }
                    encoded_line.push(' '); // Space between characters
                }
                // Remove trailing space
                if encoded_line.ends_with(' ') {
                    encoded_line.pop();
                }
                (encoded_line, ending)
            })
            .collect();
        Ok(join_with_line_endings(&encoded))
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let decoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let hex_values: Vec<u16> = line
                    .split_whitespace()
                    .filter_map(|s| u16::from_str_radix(s, 16).ok())
                    .collect();

                let mut decoded_line = String::new();
                let mut i = 0;
                while i < hex_values.len() {
                    let code_unit = hex_values[i];
                    if (0xD800..=0xDBFF).contains(&code_unit) && i + 1 < hex_values.len() {
                        // High surrogate followed by low surrogate
                        let low_surrogate = hex_values[i + 1];
                        if (0xDC00..=0xDFFF).contains(&low_surrogate) {
                            let high = (code_unit - 0xD800) as u32;
                            let low = (low_surrogate - 0xDC00) as u32;
                            let codepoint = 0x10000 + ((high << 10) | low);
                            if let Some(c) = char::from_u32(codepoint) {
                                decoded_line.push(c);
                            }
                            i += 2;
                            continue;
                        }
                    }
                    if let Some(c) = char::from_u32(code_unit as u32) {
                        decoded_line.push(c);
                    }
                    i += 1;
                }
                (decoded_line, ending)
            })
            .collect();
        Ok(join_with_line_endings(&decoded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_utf16() {
        let codec = Utf16Codec;
        assert_eq!(codec.encode("Hello").unwrap(), "0048 0065 006C 006C 006F");
        assert_eq!(codec.encode("你好").unwrap(), "4F60 597D");
    }

    #[test]
    fn test_decode_utf16() {
        let codec = Utf16Codec;
        assert_eq!(codec.decode("0048 0065 006C 006C 006F").unwrap(), "Hello");
        assert_eq!(codec.decode("4F60 597D").unwrap(), "你好");
    }

    #[test]
    fn test_surrogate_pairs() {
        let codec = Utf16Codec;
        // Test with emoji (surrogate pairs)
        let emoji = "😀";
        let encoded = codec.encode(emoji).unwrap();
        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, emoji);
    }
}
