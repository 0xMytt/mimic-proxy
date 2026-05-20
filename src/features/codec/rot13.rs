//! ROT13 encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};

/// ROT13 codec
///
/// Simple letter substitution cipher that replaces a letter with the 13th letter after it in the alphabet.
/// ROT13 is its own inverse - applying it twice returns the original text.
#[derive(Debug, Clone, Copy)]
pub struct Rot13Codec;

impl Codec for Rot13Codec {
    fn name(&self) -> &str {
        "ROT13"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        self.decode(input) // ROT13 is symmetric
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let transformed: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let transformed_line: String = line.chars()
                    .map(|c| {
                        if c.is_ascii_alphabetic() {
                            let base = if c.is_ascii_uppercase() { b'A' } else { b'a' };
                            let offset = (c as u8 - base + 13) % 26;
                            (base + offset) as char
                        } else {
                            c
                        }
                    })
                    .collect();
                (transformed_line, ending)
            })
            .collect();
        Ok(join_with_line_endings(&transformed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rot13() {
        let codec = Rot13Codec;
        assert_eq!(codec.encode("Hello").unwrap(), "Uryyb");
        assert_eq!(codec.decode("Uryyb").unwrap(), "Hello");
        assert_eq!(codec.encode("ROT13").unwrap(), "EBG13");
    }

    #[test]
    fn test_rot13_preserve_case() {
        let codec = Rot13Codec;
        assert_eq!(codec.encode("Hello World").unwrap(), "Uryyb Jbeyq");
    }

    #[test]
    fn test_rot13_symmetric() {
        let codec = Rot13Codec;
        let original = "Hello, World!";
        let encoded = codec.encode(original).unwrap();
        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }
}
