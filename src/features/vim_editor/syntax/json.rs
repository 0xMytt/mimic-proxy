use std::collections::HashMap;
use ratatui::style::{Style, Modifier};
use ratatui::text::{Line, Span};
use tree_sitter::{Parser, Query, QueryCursor};
use tree_sitter::StreamingIterator;
use crate::shared::infrastructure::theme::THEME;

fn style_string() -> Style {
    Style::default().fg(THEME.ansi_green)
}

fn style_key() -> Style {
    Style::default().fg(THEME.ansi_cyan)
}

fn style_number() -> Style {
    Style::default().fg(THEME.ansi_yellow)
}

fn style_keyword() -> Style {
    Style::default().fg(THEME.ansi_magenta)
}

fn style_escape() -> Style {
    Style::default().fg(THEME.ansi_bright_yellow)
}

fn style_comment() -> Style {
    Style::default().fg(THEME.ansi_bright_black)
}

fn style_default() -> Style {
    Style::default().fg(THEME.ansi_white)
}

fn get_capture_style(query: &Query, capture_index: u32) -> Style {
    let name = query.capture_names()[capture_index as usize];
    match name {
        "string.special.key" => style_key(),
        "string" => style_string(),
        "number" => style_number(),
        "constant.builtin" => style_keyword(),
        "escape" => style_escape(),
        "comment" => style_comment(),
        _ => style_default(),
    }
}

pub fn highlight(body: &str) -> Vec<Line<'static>> {
    let mut parser = Parser::new();
    if parser.set_language(&tree_sitter_json::LANGUAGE.into()).is_err() {
        return fallback(body);
    }
    let tree = match parser.parse(body, None) {
        Some(t) => t,
        None => return fallback(body),
    };

    let query = match Query::new(
        &tree_sitter_json::LANGUAGE.into(),
        tree_sitter_json::HIGHLIGHTS_QUERY,
    ) {
        Ok(q) => q,
        Err(_) => return fallback(body),
    };

    let root_node = tree.root_node();
    let mut query_cursor = QueryCursor::new();
    let mut matches = query_cursor.matches(&query, root_node, body.as_bytes());

    let mut cap_ranges: Vec<(usize, usize, usize, usize, Style)> = Vec::new();

    while let Some(match_) = matches.next() {
        for capture in match_.captures {
            let node = capture.node;
            let style = get_capture_style(&query, capture.index);
            let start = node.start_position();
            let end = node.end_position();
            cap_ranges.push((start.row, start.column, end.row, end.column, style));
        }
    }

    cap_ranges.sort_by_key(|&(sr, sc, _, _, _)| (sr, sc));

    let mut lines = Vec::new();
    for (line_idx, line) in body.lines().enumerate() {
        let mut spans = Vec::new();
        let line_caps: Vec<_> = cap_ranges.iter()
            .filter(|(sr, _, er, _, _)| *sr <= line_idx && *er >= line_idx)
            .collect();

        if line_caps.is_empty() {
            spans.push(Span::styled(line.to_string(), style_default()));
        } else {
            let mut pos = 0;
            for &&(sr, sc, er, ec, style) in &line_caps {
                if sr > line_idx || er < line_idx {
                    continue;
                }
                let start_col = if sr == line_idx { sc } else { 0 };
                let end_col = if er == line_idx { ec.min(line.len()) } else { line.len() };

                if start_col > pos && start_col <= line.len() {
                    spans.push(Span::styled(line[pos..start_col].to_string(), style_default()));
                }
                if start_col <= line.len() {
                    let end = end_col.min(line.len());
                    spans.push(Span::styled(line[start_col..end].to_string(), style));
                }
                pos = end_col;
            }
            if pos < line.len() {
                spans.push(Span::styled(line[pos..].to_string(), style_default()));
            }
        }

        lines.push(Line::from(spans));
    }

    lines
}

pub fn highlight_with_cache(body: &str) -> HashMap<usize, Vec<Span<'static>>> {
    let lines = highlight(body);
    let mut map = HashMap::new();
    for (i, line) in lines.into_iter().enumerate() {
        map.insert(i, line.into_iter().map(|s| s).collect());
    }
    map
}

pub fn highlight_line(line: &str) -> Vec<Span<'static>> {
    vec![Span::styled(line.to_string(), style_default())]
}

fn fallback(body: &str) -> Vec<Line<'static>> {
    body.lines().map(|line| {
        Line::from(vec![Span::styled(line.to_string(), style_default())])
    }).collect()
}
