//! Hex encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};
use hex;

/// Hex codec
///
/// Encodes: Converts bytes to hexadecimal representation
/// Decodes: Converts hexadecimal back to string
#[derive(Debug, Clone, Copy)]
pub struct HexCodec;

impl Codec for HexCodec {
    fn name(&self) -> &str {
        "Hex"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let encoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let encoded_line = hex::encode(line);
                (encoded_line, ending)
            })
            .collect();
        Ok(join_with_line_endings(&encoded))
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let decoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                match hex::decode(line) {
                    Ok(bytes) => {
                        match String::from_utf8(bytes) {
                            Ok(s) => (s, ending),
                            Err(_) => ("[Invalid UTF-8]".to_string(), ending),
                        }
                    }
                    Err(_) => ("[Invalid hex]".to_string(), ending),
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
    fn test_encode_hex() {
        let codec = HexCodec;
        assert_eq!(codec.encode("Hello").unwrap(), "48656c6c6f");
        assert_eq!(codec.encode("你好").unwrap(), "e4bda0e5a5bd");
    }

    #[test]
    fn test_decode_hex() {
        let codec = HexCodec;
        assert_eq!(codec.decode("48656c6c6f").unwrap(), "Hello");
        assert_eq!(codec.decode("e4bda0e5a5bd").unwrap(), "你好");
    }

    #[test]
    fn test_preserve_line_endings() {
        let codec = HexCodec;
        let input = "48656c6c6f\r\n576f726c64";
        let result = codec.decode(input).unwrap();
        assert_eq!(result, "Hello\r\nWorld");
    }
}
