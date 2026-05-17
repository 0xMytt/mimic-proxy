use std::collections::HashMap;
use ratatui::style::{Style, Modifier};
use ratatui::text::{Line, Span};
use tree_sitter::{Parser, Query, QueryCursor};
use tree_sitter::StreamingIterator;
use crate::shared::infrastructure::theme::THEME;
use super::{form, xml, plain, json};
use tracing;

const HIGHLIGHTS_QUERY: &str = "
(method) @method
(target_url) @string.special.url
(http_version) @constant
(status_code) @number
(status_text) @string
(header name: (_) @property)
(header \":\" @punctuation.delimiter)
(header value: (_) @string)
(comment) @comment
(request_separator) @comment
";

struct CapRange {
    start_row: usize,
    start_col: usize,
    end_row: usize,
    end_col: usize,
    style: Style,
}

fn capture_style(name: &str) -> Style {
    match name {
        "method" => Style::default().fg(THEME.ansi_green).add_modifier(Modifier::BOLD),
        "string.special.url" => Style::default().fg(THEME.ansi_cyan),
        "constant" => Style::default().fg(THEME.ansi_yellow),
        "number" => Style::default().fg(THEME.ansi_yellow),
        "string" => Style::default().fg(THEME.ansi_green),
        "property" => Style::default().fg(THEME.ansi_blue),
        "punctuation.delimiter" => Style::default().fg(THEME.ansi_bright_black),
        "comment" => Style::default().fg(THEME.ansi_bright_black),
        _ => Style::default().fg(THEME.ansi_white),
    }
}

fn style_default() -> Style {
    Style::default().fg(THEME.ansi_white)
}

fn try_parse_http(text: &str) -> Option<(tree_sitter::Tree, tree_sitter::Query)> {
    tracing::debug!("try_parse_http: START, text_len={}, text_preview={}", text.len(), text.chars().take(100).collect::<String>());
    let mut parser = Parser::new();
    if let Err(e) = parser.set_language(&tree_sitter_http::LANGUAGE.into()) {
        tracing::warn!("try_parse_http: set_language failed: {:?}", e);
        return None;
    }
    let tree = match parser.parse(text, None) {
        Some(t) => {
            tracing::debug!("try_parse_http: parse SUCCESS");
            t
        }
        None => {
            tracing::warn!("try_parse_http: parse FAILED (returned None)");
            return None;
        }
    };
    let root = tree.root_node();
    tracing::debug!("try_parse_http: root_node kind={:?}, child_count={}, has_error={}", root.kind(), root.child_count(), root.has_error());
    for i in 0..root.child_count().min(5) {
        if let Some(child) = root.child(i) {
            tracing::debug!("try_parse_http:   child[{}] kind={:?}, is_named={}, start={}:{}, end={}:{}, has_error={}", i, child.kind(), child.is_named(), child.start_position().row, child.start_position().column, child.end_position().row, child.end_position().column, child.has_error());
        }
    }
    let query = match Query::new(&tree_sitter_http::LANGUAGE.into(), HIGHLIGHTS_QUERY) {
        Ok(q) => {
            tracing::debug!("try_parse_http: query created successfully");
            q
        }
        Err(e) => {
            tracing::warn!("try_parse_http: query creation failed: {:?}", e);
            return None;
        }
    };
    tracing::debug!("try_parse_http: SUCCESS");
    Some((tree, query))
}

pub fn highlight(http_message: &str) -> Option<Vec<Line<'static>>> {
    tracing::debug!("highlight: START, msg_len={}", http_message.len());
    let (tree, query) = try_parse_http(http_message)?;
    let root_node = tree.root_node();
    let mut query_cursor = QueryCursor::new();
    let mut matches = query_cursor.matches(&query, root_node, http_message.as_bytes());
    tracing::debug!("highlight: query_cursor.matches created");

    let mut cap_ranges: Vec<CapRange> = Vec::new();

    while let Some(match_) = matches.next() {
        for capture in match_.captures {
            let node = capture.node;
            let name = query.capture_names()[capture.index as usize];
            let style = capture_style(name);
            let start = node.start_position();
            let end = node.end_position();
            cap_ranges.push(CapRange {
                start_row: start.row,
                start_col: start.column,
                end_row: end.row,
                end_col: end.column,
                style,
            });
        }
    }

    tracing::debug!("highlight: captured {} ranges", cap_ranges.len());
    cap_ranges.sort_by_key(|r| (r.start_row, r.start_col));

    let content_type = find_content_type(http_message);
    let body_start_index = find_body_start(http_message);
    let body_cache = content_type.as_ref().and_then(|ct| {
        let bs = body_start_index?;
        let body_text: String = http_message.lines().skip(bs).collect::<Vec<_>>().join("\n");
        if body_text.is_empty() { None }
        else { Some(highlight_body_sub(ct, &body_text)) }
    });

    let lines: Vec<&str> = http_message.lines().collect();
    let mut result = Vec::new();

    for (line_idx, line) in lines.iter().enumerate() {
        let is_body = body_start_index.map_or(false, |bs| line_idx >= bs);

        let spans = if is_body {
            if let Some(ref cache) = body_cache {
                let body_line_idx = line_idx - body_start_index.unwrap();
                if let Some(spans) = cache.get(&body_line_idx) {
                    expand_spans_to_chars(spans)
                } else {
                    char_spans_from_captures(line, line_idx, &cap_ranges)
                }
            } else {
                char_spans_from_captures(line, line_idx, &cap_ranges)
            }
        } else {
            char_spans_from_captures(line, line_idx, &cap_ranges)
        };

        result.push(Line::from(spans));
    }

    if result.is_empty() {
        result.push(Line::from(vec![Span::styled(http_message.to_string(), style_default())]));
    }

    tracing::debug!("highlight: END, result_lines={}", result.len());
    Some(result)
}

pub fn highlight_with_cache(http_message: &str) -> Option<HashMap<usize, Vec<Span<'static>>>> {
    match highlight(http_message) {
        Some(lines) => {
            let map: HashMap<usize, Vec<Span<'static>>> = lines.into_iter().enumerate().map(|(i, line)| {
                (i, line.into_iter().map(|s| s).collect())
            }).collect();
            Some(map)
        }
        None => None,
    }
}

pub fn is_http_message(text: &str) -> bool {
    try_parse_http(text).is_some()
}

fn expand_spans_to_chars(spans: &[Span<'static>]) -> Vec<Span<'static>> {
    let mut result = Vec::new();
    for span in spans {
        for c in span.content.chars() {
            result.push(Span::styled(c.to_string(), span.style));
        }
    }
    result
}

fn char_spans_from_captures(line: &str, line_idx: usize, cap_ranges: &[CapRange]) -> Vec<Span<'static>> {
    let line_caps: Vec<&CapRange> = cap_ranges.iter()
        .filter(|r| r.start_row <= line_idx && r.end_row >= line_idx)
        .collect();

    if line_caps.is_empty() {
        return line.chars().map(|c| Span::styled(c.to_string(), style_default())).collect();
    }

    let mut char_spans: Vec<(char, Style)> = Vec::new();
    let mut pos = 0;
    let line_len = line.len();

    for cap in &line_caps {
        let start_col = if cap.start_row == line_idx { cap.start_col } else { 0 };
        let end_col = if cap.end_row == line_idx { cap.end_col.min(line_len) } else { line_len };

        if start_col > pos && start_col <= line_len {
            for c in line[pos..start_col].chars() {
                char_spans.push((c, style_default()));
            }
        }
        if start_col <= line_len && end_col > start_col {
            let end = end_col.min(line_len);
            for c in line[start_col..end].chars() {
                char_spans.push((c, cap.style));
            }
        }
        pos = end_col;
    }

    if pos < line_len {
        for c in line[pos..].chars() {
            char_spans.push((c, style_default()));
        }
    }

    char_spans.into_iter().map(|(c, style)| Span::styled(c.to_string(), style)).collect()
}

fn find_content_type(http_message: &str) -> Option<String> {
    for line in http_message.lines() {
        if line.to_lowercase().starts_with("content-type:") {
            return Some(line["content-type:".len()..].trim().to_string());
        }
        if line.trim().is_empty() {
            break;
        }
    }
    None
}

fn find_body_start(http_message: &str) -> Option<usize> {
    for (i, line) in http_message.lines().enumerate() {
        if i > 0 && line.trim().is_empty() {
            return Some(i + 1);
        }
    }
    None
}

fn highlight_body_sub(content_type: &str, body: &str) -> HashMap<usize, Vec<Span<'static>>> {
    let ct = content_type.to_lowercase();
    if ct.contains("json") || ct.contains("javascript") {
        json::highlight_with_cache(body)
    } else if ct.contains("x-www-form-urlencoded") {
        let lines = form::highlight(body);
        lines.into_iter().enumerate().map(|(i, line)| (i, line.into_iter().map(|s| s).collect())).collect()
    } else if ct.contains("xml") || ct.contains("soap") || ct.contains("html") {
        let lines = xml::highlight(body);
        lines.into_iter().enumerate().map(|(i, line)| (i, line.into_iter().map(|s| s).collect())).collect()
    } else {
        let lines = plain::highlight(body);
        lines.into_iter().enumerate().map(|(i, line)| (i, line.into_iter().map(|s| s).collect())).collect()
    }
}
