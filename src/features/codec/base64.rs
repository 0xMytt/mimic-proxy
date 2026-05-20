//! Base64 encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};
use base64::{Engine as _, engine::general_purpose};

/// Base64 codec
///
/// Standard Base64 encoding/decoding
#[derive(Debug, Clone, Copy)]
pub struct Base64Codec;

impl Codec for Base64Codec {
    fn name(&self) -> &str {
        "Base64"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let encoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let encoded_line = general_purpose::STANDARD.encode(line);
                (encoded_line, ending)
            })
            .collect();
        Ok(join_with_line_endings(&encoded))
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let decoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                match general_purpose::STANDARD.decode(line) {
                    Ok(bytes) => {
                        match String::from_utf8(bytes) {
                            Ok(s) => (s, ending),
                            Err(_) => ("[Invalid UTF-8]".to_string(), ending),
                        }
                    }
                    Err(_) => ("[Invalid Base64]".to_string(), ending),
                }
            })
            .collect();
        Ok(join_with_line_endings(&decoded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_base64() {
        let codec = Base64Codec;
        assert_eq!(codec.encode("Hello").unwrap(), "SGVsbG8=");
        assert_eq!(codec.encode("Hello World").unwrap(), "SGVsbG8gV29ybGQ=");
    }

    #[test]
    fn test_decode_base64() {
        let codec = Base64Codec;
        assert_eq!(codec.decode("SGVsbG8=").unwrap(), "Hello");
        assert_eq!(codec.decode("SGVsbG8gV29ybGQ=").unwrap(), "Hello World");
    }

    #[test]
    fn test_preserve_line_endings() {
        let codec = Base64Codec;
        let input = "SGVsbG8=\r\nV29ybGQ=";
        let result = codec.decode(input).unwrap();
        assert!(result.contains('\r'));
        assert!(result.contains('\n'));
    }
}
