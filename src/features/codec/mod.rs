//! String encoding/decoding feature
//!
//! Provides various encoding and decoding utilities for HTTP packet editing.
//! Line endings (\r\n) are preserved during encoding/decoding operations.

mod ascii;
mod base64;
mod hex;
mod html;
mod rot13;
mod url;
mod utf16;
mod utf8;

#[cfg(test)]
mod http_tests;

pub use ascii::*;
pub use base64::*;
pub use hex::*;
pub use html::*;
pub use rot13::*;
pub use url::*;
pub use utf16::*;
pub use utf8::*;

/// Common encoding/decoding interface
pub trait Codec {
    /// Encode the input string
    fn encode(&self, input: &str) -> Result<String, CodecError>;

    /// Decode the input string
    fn decode(&self, input: &str) -> Result<String, CodecError>;

    /// Get the codec name
    fn name(&self) -> &str;
}

/// Codec error types
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    InvalidInput(String),
    EncodingFailed(String),
    DecodingFailed(String),
    UnsupportedEncoding(String),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::InvalidInput(msg) => write!(f, "Invalid input: {}", msg),
            CodecError::EncodingFailed(msg) => write!(f, "Encoding failed: {}", msg),
            CodecError::DecodingFailed(msg) => write!(f, "Decoding failed: {}", msg),
            CodecError::UnsupportedEncoding(msg) => write!(f, "Unsupported encoding: {}", msg),
        }
    }
}

impl std::error::Error for CodecError {}

/// Split input into lines while preserving line endings
/// Returns a vector of (line_content, line_ending) tuples
/// line_ending can be "\r\n", "\n", or "" (for last line)
fn split_with_line_endings(input: &str) -> Vec<(&str, &str)> {
    let mut result = Vec::new();
    let mut remaining = input;

    while let Some(pos) = remaining.find('\n') {
        let line = &remaining[..pos];
        let ending = if pos > 0 && remaining.as_bytes()[pos - 1] == b'\r' {
            // Line ends with \r\n
            if line.ends_with('\r') {
                (&line[..line.len() - 1], "\r\n")
            } else {
                (line, "\n")
            }
        } else {
            (line, "\n")
        };

        result.push(ending);
        remaining = &remaining[pos + 1..];
    }

    // Add the last line (always add at least one entry)
    if !remaining.is_empty() || input.ends_with('\n') || result.is_empty() {
        result.push((remaining, ""));
    }

    result
}

/// Join lines with their original line endings
fn join_with_line_endings(lines: &[(impl AsRef<str>, &str)]) -> String {
    lines.iter()
        .flat_map(|(content, ending)| {
            let content = content.as_ref();
            [content, *ending]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_with_line_endings() {
        let input = "line1\r\nline2\nline3";
        let lines = split_with_line_endings(input);
        assert_eq!(lines, vec![
            ("line1", "\r\n"),
            ("line2", "\n"),
            ("line3", ""),
        ]);
    }

    #[test]
    fn test_split_with_line_endings_empty() {
        let lines = split_with_line_endings("");
        assert_eq!(lines, vec![("", "")]);
    }

    #[test]
    fn test_join_with_line_endings() {
        let lines = vec![
            ("line1", "\r\n"),
            ("line2", "\n"),
            ("line3", ""),
        ];
        let result = join_with_line_endings(&lines);
        assert_eq!(result, "line1\r\nline2\nline3");
    }
}
