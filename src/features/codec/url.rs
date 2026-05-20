//! URL encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};
use percent_encoding::{utf8_percent_encode, percent_decode, AsciiSet, NON_ALPHANUMERIC};

/// Custom encode set for URL encoding
/// Encodes everything except alphanumerics and: - _ . ~
const URL_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// URL codec
///
/// Encodes: Percent-encodes special characters
/// Decodes: Decodes percent-encoded characters
#[derive(Debug, Clone, Copy)]
pub struct UrlCodec;

impl Codec for UrlCodec {
    fn name(&self) -> &str {
        "URL"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let encoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let encoded_line: String = utf8_percent_encode(line, URL_ENCODE_SET)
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
                let decoded_line: String = percent_decode(line.as_bytes())
                    .map(|b| b as char)
                    .collect();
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
    fn test_encode_url() {
        let codec = UrlCodec;
        assert_eq!(codec.encode("hello world").unwrap(), "hello%20world");
        assert_eq!(codec.encode("a&b=c").unwrap(), "a%26b%3Dc");
    }

    #[test]
    fn test_decode_url() {
        let codec = UrlCodec;
        assert_eq!(codec.decode("hello%20world").unwrap(), "hello world");
        assert_eq!(codec.decode("a%26b%3Dc").unwrap(), "a&b=c");
    }

    #[test]
    fn test_url_plus_to_space() {
        let codec = UrlCodec;
        // Note: percent_encoding doesn't convert + to space by default
        // This is application/x-www-form-urlencoded behavior, not URL encoding
        assert_eq!(codec.decode("hello+world").unwrap(), "hello+world");
    }
}
