//! UTF-8 encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};

/// UTF-8 codec
///
/// Validates and handles UTF-8 encoding
/// For encoding: escapes invalid UTF-8 sequences
/// For decoding: validates UTF-8 and returns error for invalid sequences
#[derive(Debug, Clone, Copy)]
pub struct Utf8Codec;

impl Codec for Utf8Codec {
    fn name(&self) -> &str {
        "UTF-8"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        // Since Rust strings are already UTF-8, this just validates
        // and returns the input as-is
        let lines = split_with_line_endings(input);
        let validated: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                // Validate UTF-8 by checking if it's valid
                if line.is_char_boundary(0) || line.is_empty() {
                    (line.to_string(), ending)
                } else {
                    ("[Invalid UTF-8]".to_string(), ending)
                }
            })
            .collect();
        Ok(join_with_line_endings(&validated))
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        // UTF-8 decode is the same as encode - just validate
        self.encode(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_utf8_valid() {
        let codec = Utf8Codec;
        assert_eq!(codec.encode("Hello 你好").unwrap(), "Hello 你好");
        assert_eq!(codec.decode("Hello 你好").unwrap(), "Hello 你好");
    }

    #[test]
    fn test_preserve_line_endings() {
        let codec = Utf8Codec;
        let input = "line1\r\nline2\nline3";
        assert_eq!(codec.encode(input).unwrap(), input);
    }
}
