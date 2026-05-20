//! HTML entity encoding/decoding

use super::{Codec, CodecError, split_with_line_endings, join_with_line_endings};
use html_escape;

/// HTML codec
///
/// Encodes: Escapes HTML special characters
/// Decodes: Unescapes HTML entities
#[derive(Debug, Clone, Copy)]
pub struct HtmlCodec;

impl Codec for HtmlCodec {
    fn name(&self) -> &str {
        "HTML"
    }

    fn encode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let encoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let encoded_line = html_escape::encode_text(line);
                (encoded_line.to_string(), ending)
            })
            .collect();
        Ok(join_with_line_endings(&encoded))
    }

    fn decode(&self, input: &str) -> Result<String, CodecError> {
        let lines = split_with_line_endings(input);
        let decoded: Vec<(String, &str)> = lines.into_iter()
            .map(|(line, ending)| {
                let decoded_line = html_escape::decode_html_entities(line);
                (decoded_line.to_string(), ending)
            })
            .collect();
        Ok(join_with_line_endings(&decoded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_html() {
        let codec = HtmlCodec;
        assert_eq!(codec.encode("<div>Hello</div>").unwrap(), "&lt;div&gt;Hello&lt;/div&gt;");
        assert_eq!(codec.encode("a & b").unwrap(), "a &amp; b");
    }

    #[test]
    fn test_decode_html() {
        let codec = HtmlCodec;
        assert_eq!(codec.decode("&lt;div&gt;Hello&lt;/div&gt;").unwrap(), "<div>Hello</div>");
        assert_eq!(codec.decode("a &amp; b").unwrap(), "a & b");
    }

    #[test]
    fn test_numeric_entities() {
        let codec = HtmlCodec;
        assert_eq!(codec.decode("&#65;").unwrap(), "A");
        assert_eq!(codec.decode("&#x41;").unwrap(), "A");
    }
}
