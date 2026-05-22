use std::collections::HashMap;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use tree_sitter::{Parser, Query, QueryCursor};
#[cfg(test)]
use tree_sitter::Node;
use tree_sitter::StreamingIterator;
use crate::shared::infrastructure::theme::THEME;

#[cfg(test)]
fn print_node(node: &Node, source: &str, indent: usize) {
    let kind = node.kind();
    let start = node.start_position();
    let end = node.end_position();

    let indent_str = "  ".repeat(indent);
    println!("{}[{}: {}:{} - {}:{}]", indent_str, kind, start.row, start.column, end.row, end.column);

    for i in 0..node.child_count() {
        if let Some(child) = node.child(i) {
            print_node(&child, source, indent + 1);
        }
    }
}

fn style_tag() -> Style {
    Style::default().fg(THEME.ansi_blue)
}

fn style_attribute_name() -> Style {
    Style::default().fg(THEME.ansi_yellow)
}

fn style_attribute_value() -> Style {
    Style::default().fg(THEME.ansi_green)
}

fn style_comment() -> Style {
    Style::default().fg(THEME.ansi_bright_black)
}

fn style_punctuation() -> Style {
    Style::default().fg(THEME.ansi_bright_black)
}

fn style_constant() -> Style {
    Style::default().fg(THEME.ansi_magenta)
}

fn style_text() -> Style {
    Style::default().fg(THEME.ansi_white)
}

fn style_default() -> Style {
    Style::default().fg(THEME.ansi_white)
}

/// 根据 capture name 获取样式
fn get_capture_style(capture_name: &str) -> Style {
    match capture_name {
        "tag" => style_tag(),
        "attribute" => style_attribute_name(),
        "string" => style_attribute_value(),
        "comment" => style_comment(),
        "constant" => style_constant(),
        "variable" => style_constant(),
        "keyword" => style_constant(),
        "keyword.directive" => style_constant(),
        "error" => style_comment(),
        "markup.link.url" => style_attribute_value(),
        "markup.link.label" => style_text(),
        "markup.bold" => style_text(),
        "markup.italic" => style_text(),
        "markup.strikethrough" => style_text(),
        "string.special.symbol" => style_constant(),
        "punctuation.bracket" => style_punctuation(),
        "punctuation.delimiter" => style_punctuation(),
        _ => style_default(),
    }
}

pub fn highlight(body: &str) -> Vec<Line<'static>> {
    let content_lower = body.to_lowercase();

    // 检测语言类型
    let (language_ref, query_str) = if content_lower.contains("<!doctype") ||
       content_lower.contains("<html") ||
       content_lower.contains("<head") ||
       content_lower.contains("<body") ||
       content_lower.contains("<div") ||
       content_lower.contains("<span") {
        // HTML
        (&tree_sitter_html::LANGUAGE.into(), get_html_query())
    } else {
        // XML
        (&tree_sitter_xml::LANGUAGE_XML.into(), get_xml_query())
    };

    // 创建 parser
    let mut parser = Parser::new();
    if parser.set_language(language_ref).is_err() {
        return fallback(body);
    }

    // 解析
    let tree = match parser.parse(body, None) {
        Some(t) => t,
        None => return fallback(body),
    };

    // 创建 query
    let query = match Query::new(language_ref, query_str) {
        Ok(q) => q,
        Err(_) => return fallback(body),
    };

    // 执行 query
    let _root_node = tree.root_node();

    // 执行 query
    let root_node = tree.root_node();
    let mut query_cursor = QueryCursor::new();
    let mut matches = query_cursor.matches(&query, root_node, body.as_bytes());

    // 收集所有 capture 的范围
    let mut cap_ranges: Vec<(usize, usize, usize, usize, Style)> = Vec::new();

    while let Some(match_) = matches.next() {
        for capture in match_.captures {
            let node = capture.node;
            let capture_index = capture.index as usize;
            let capture_name = query.capture_names()[capture_index];
            let style = get_capture_style(capture_name);

            let start = node.start_position();
            let end = node.end_position();
            cap_ranges.push((start.row, start.column, end.row, end.column, style));
        }
    }

    // 按位置排序
    cap_ranges.sort_by_key(|&(sr, sc, _, _, _)| (sr, sc));

    // 生成高亮行
    let mut lines = Vec::new();
    for (line_idx, line) in body.lines().enumerate() {
        let mut spans = Vec::new();
        let line_caps: Vec<_> = cap_ranges.iter()
            .filter(|(sr, _, er, _, _)| *sr <= line_idx && *er >= line_idx)
            .collect();

        if line_caps.is_empty() {
            spans.push(Span::styled(line.to_string(), style_text()));
        } else {
            let mut pos = 0;
            for &&(sr, sc, er, ec, style) in &line_caps {
                if sr > line_idx || er < line_idx {
                    continue;
                }
                let start_col = if sr == line_idx { sc } else { 0 };
                let end_col = if er == line_idx { ec.min(line.len()) } else { line.len() };

                if start_col > pos && start_col <= line.len() {
                    spans.push(Span::styled(line[pos..start_col].to_string(), style_text()));
                }
                if start_col <= line.len() {
                    let end = end_col.min(line.len());
                    spans.push(Span::styled(line[start_col..end].to_string(), style));
                }
                pos = end_col;
            }
            if pos < line.len() {
                spans.push(Span::styled(line[pos..].to_string(), style_text()));
            }
        }

        lines.push(Line::from(spans));
    }

    lines
}

fn get_html_query() -> &'static str {
    // 根据 tree-sitter-html 的实际节点名称编写 query
    "(start_tag (tag_name) @tag)
     (end_tag (tag_name) @tag)
     (self_closing_tag (tag_name) @tag)
     (attribute (attribute_name) @attribute)
     (attribute (attribute_value) @string)
     (comment) @comment
     (doctype) @constant"
}

fn get_xml_query() -> &'static str {
    // 根据 tree-sitter-xml 的实际节点名称编写 query
    "(STag (Name) @tag)
     (ETag (Name) @tag)
     (Attribute (Name) @attribute)
     (Attribute (AttValue) @string)
     (CharData) @text"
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
    vec![Span::styled(line.to_string(), style_text())]
}

fn fallback(body: &str) -> Vec<Line<'static>> {
    body.lines().map(|line| {
        Line::from(vec![Span::styled(line.to_string(), style_text())])
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_html_parsing() {
        let html = r#"<!DOCTYPE html><!--STATUS OK-->
<html>
<body>
    <div class="test">Content</div>
</body>
</html>"#;

        println!("\n=== HTML tree-sitter 解析测试 ===");
        let lines = highlight(html);

        // 检查第一行 (DOCTYPE + 注释)
        assert!(!lines.is_empty(), "应该有高亮结果");
        let first_line = &lines[0];
        println!("行 0: {} 个 spans", first_line.spans.len());

        // 打印前几行的 spans 数量
        for (i, line) in lines.iter().take(3).enumerate() {
            println!("行 {}: {} 个 spans", i, line.spans.len());
            for (j, span) in line.spans.iter().take(5).enumerate() {
                if span.content.len() <= 20 {
                    println!("  Span {}: '{}' {:?}", j, span.content, span.style);
                }
            }
        }
    }

    #[test]
    fn test_xml_parsing() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<root>
    <child id="1" name="test">Content</child>
</root>"#;

        println!("\n=== XML tree-sitter 解析测试 ===");

        // 直接测试 tree-sitter 解析
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&tree_sitter_xml::LANGUAGE_XML.into()).unwrap();
        let tree = parser.parse(xml, None).unwrap();
    let _root_node = tree.root_node();

        println!("\n=== tree-sitter 解析树 ===");
        print_node(&_root_node, xml, 0);

        let lines = highlight(xml);

        assert!(!lines.is_empty(), "应该有高亮结果");

        // 打印前几行的 spans 数量
        for (i, line) in lines.iter().take(3).enumerate() {
            println!("行 {}: {} 个 spans", i, line.spans.len());
            for (j, span) in line.spans.iter().take(5).enumerate() {
                if span.content.len() <= 20 {
                    println!("  Span {}: '{}' {:?}", j, span.content, span.style);
                }
            }
        }
    }
}
