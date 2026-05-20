//! ASCII encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};

/// ASCII codec
///
/// Encodes: Converts non-ASCII characters to their numeric representation
/// Decodes: Converts numeric representations back to characters
#[derive(Debug, Clone, Copy)]
pub struct AsciiCodec;

impl Codec for AsciiCodec {
    fn name(&self) -> &str {
        "ASCII"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let encoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let encoded_line: String = line.chars()
                    .map(|c| {
                        if c.is_ascii() {
                            c.to_string()
                        } else {
                            format!("\\u{{{:04x}}}", c as u32)
                        }
                    })
                    .collect();
                (encoded_line, ending)
            })
            .collect();
        Ok(join_with_line_endings(&encoded))
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let decoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let mut decoded_line = String::new();
                let mut chars = line.chars().peekable();

                while let Some(c) = chars.next() {
                    if c == '\\' && chars.peek() == Some(&'u') {
                        chars.next(); // consume 'u'
                        if chars.peek() == Some(&'{') {
                            chars.next(); // consume '{'
                            let mut hex = String::new();
                            while let Some(&hc) = chars.peek() {
                                if hc.is_ascii_hexdigit() && hex.len() < 4 {
                                    hex.push(hc);
                                    chars.next();
                                } else if hc == '}' {
                                    chars.next(); // consume '}'
                                    break;
                                } else {
                                    break;
                                }
                            }
                            if let Ok(codepoint) = u32::from_str_radix(&hex, 16) {
                                if let Some(ch) = char::from_u32(codepoint) {
                                    decoded_line.push(ch);
                                } else {
                                    decoded_line.push_str(&format!("\\u{{{:x}}}", codepoint));
                                }
                            } else {
                                decoded_line.push_str(&format!("\\u{{{}x}}", hex));
                            }
                        } else {
                            decoded_line.push(c);
                            decoded_line.push('u');
                        }
                    } else {
                        decoded_line.push(c);
                    }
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
    fn test_encode_ascii() {
        let codec = AsciiCodec;
        assert_eq!(codec.encode("Hello").unwrap(), "Hello");
        assert_eq!(codec.encode("你好").unwrap(), "\\u{4f60}\\u{597d}");
    }

    #[test]
    fn test_decode_ascii() {
        let codec = AsciiCodec;
        assert_eq!(codec.decode("Hello").unwrap(), "Hello");
        assert_eq!(codec.decode("\\u{4f60}\\u{597d}").unwrap(), "你好");
    }

    #[test]
    fn test_preserve_line_endings() {
        let codec = AsciiCodec;
        let input = "line1\r\nline2\nline3";
        assert_eq!(codec.encode(input).unwrap(), input);
        assert_eq!(codec.decode(input).unwrap(), input);
    }
}
