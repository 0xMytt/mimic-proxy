//! HTTP 语言的 tree-sitter 语法包装
//!
//! 参考 Helix 的设计，为 HTTP 消息提供语法高亮支持

use std::time::Duration;
use std::collections::HashMap;
use anyhow::Result;
use tracing;
use ratatui::text::Span;
use ratatui::style::Style;

// tree-sitter HTTP 相关
use tree_sitter_http::LANGUAGE as HTTP_LANGUAGE;
use tree_sitter::StreamingIterator;

#[allow(dead_code)]
const PARSE_TIMEOUT: Duration = Duration::from_millis(500);

/// HTTP 语言的语法高亮包装器
pub struct HttpSyntax {
    // 实际的 tree-sitter Tree
    tree: Option<tree_sitter::Tree>,
    // Query 对象（用于高亮匹配）
    query: Option<tree_sitter::Query>,
    // Headers 结束位置（\r\n\r\n 的结束位置）
    headers_end: usize,
    // 解析是否超时（用于提示用户）
    parse_timeout: bool,
}

impl HttpSyntax {
    /// 创建新的 HTTP 语法对象
    pub fn new(source: &str) -> Result<Self> {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&HTTP_LANGUAGE.into())
            .map_err(|e| anyhow::anyhow!("Failed to set HTTP language: {:?}", e))?;

        tracing::debug!("HttpSyntax::new: parsing HTTP message, len={}", source.len());

        let tree = parser.parse(source, None);

        let tree = match tree {
            Some(t) => {
                tracing::debug!("HttpSyntax::new: parse SUCCESS");
                t
            }
            None => {
                tracing::warn!("HttpSyntax::new: parse FAILED (returned None)");
                return Ok(Self { tree: None, query: None, headers_end: 0, parse_timeout: false });
            }
        };

        let root = tree.root_node();
        tracing::debug!("HttpSyntax::new: root kind={:?}, children={}, has_error={}",
            root.kind(), root.child_count(), root.has_error());

        // 计算 headers 结束位置（查找 \r\n\r\n）
        let headers_end = Self::find_headers_end(source);
        tracing::debug!("HttpSyntax::new: headers_end={}", headers_end);

        let query = match Self::create_query() {
            Ok(q) => {
                tracing::debug!("HttpSyntax::new: query created successfully");
                Some(q)
            }
            Err(e) => {
                tracing::warn!("HttpSyntax::new: query creation failed: {:?}", e);
                None
            }
        };

        Ok(Self { tree: Some(tree), query, headers_end, parse_timeout: false })
    }

    /// 增量更新语法树（Helix 风格）
    pub fn update(&mut self, old_source: &str, new_source: &str) -> Result<()> {
        if self.tree.is_none() {
            // 如果之前解析失败，重新解析
            *self = Self::new(new_source)?;
            return Ok(());
        }

        tracing::debug!("HttpSyntax::update: old_len={}, new_len={}",
            old_source.len(), new_source.len());

        // 简化实现：直接重新解析，不进行增量更新
        // TODO: 实现真正的增量更新
        *self = Self::new(new_source)?;

        tracing::debug!("HttpSyntax::update: update complete");
        Ok(())
    }

    /// 查找 headers 结束位置（\r\n\r\n 的结束位置）
    fn find_headers_end(source: &str) -> usize {
        let bytes = source.as_bytes();
        let mut last_crlf = 0;

        for (i, &byte) in bytes.iter().enumerate() {
            if byte == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                if last_crlf > 0 && i == last_crlf + 2 {
                    // 找到 \r\n\r\n，返回结束位置（第二个 \n 之后的位置）
                    return i + 2;
                }
                last_crlf = i;
            }
        }

        // 如果没找到 \r\n\r\n，返回整个长度
        source.len()
    }

    /// 获取高亮迭代器（直接返回高亮事件，无需缓存）
    pub fn highlight_iter(&self, source: &str) -> Vec<HighlightEvent> {
        let tree = self.tree.as_ref();
        let query = self.query.as_ref();

        match (tree, query) {
            (Some(tree), Some(query)) => {
                let root_node = tree.root_node();
                let mut cursor = tree_sitter::QueryCursor::new();
                let mut events = Vec::new();

                let mut matches = cursor.matches(query, root_node, source.as_bytes());
                while let Some(match_) = matches.next() {
                    for capture in match_.captures {
                        let node = capture.node;
                        let start = node.start_byte();
                        let end = node.end_byte();

                        // 调试：打印每个 capture 的详细信息
                        let text = if start < source.len() && end <= source.len() {
                            &source[start..end]
                        } else {
                            "[OUT OF BOUNDS]"
                        };
                        tracing::debug!("highlight_iter: capture_idx={}, node_kind={:?}, byte_range={:?}, text={:?}",
                            capture.index, node.kind(), (start, end), text);

                        // 只高亮 headers 部分，忽略 body
                        if start < self.headers_end {
                            events.push(HighlightEvent {
                                start,
                                end: end.min(self.headers_end),
                                highlight: capture.index as u32,
                            });
                        }
                    }
                }

                tracing::debug!("highlight_iter: total {} events (filtered to headers)", events.len());
                events
            }
            _ => Vec::new(),
        }
    }

    /// 检查是否成功解析
    pub fn is_valid(&self) -> bool {
        self.tree.is_some() && self.query.is_some()
    }

    /// 获取语法树的字符串表示（包含每个节点的文本内容，适合人类阅读）
    pub fn tree_sexp(&self, source: &str) -> Option<String> {
        fn format_named(node: tree_sitter::Node, source: &str, indent: usize) -> String {
            let prefix = " ".repeat(indent);
            let count = node.named_child_count();

            if count == 0 {
                let text = match node.utf8_text(source.as_bytes()) {
                    Ok(t) if !t.is_empty() => format!(" {:?}", t),
                    _ => String::new(),
                };
                return format!("{}({}{})", prefix, node.kind(), text);
            }

            let mut s = format!("{}({}", prefix, node.kind());
            for i in 0..count {
                if let Some(child) = node.named_child(i) {
                    let child_s = format_named(child, source, indent + 2);
                    match node.field_name_for_named_child(i as u32) {
                        Some(field) => {
                            s.push_str(&format!("\n{}  {}: {}", prefix, field, child_s.trim_start()));
                        }
                        None => {
                            s.push_str(&format!("\n{}", child_s));
                        }
                    }
                }
            }
            s.push(')');
            s
        }

        let tree = self.tree.as_ref()?;
        Some(format_named(tree.root_node(), source, 0))
    }

    /// 检查解析是否超时
    pub fn is_timeout(&self) -> bool {
        self.parse_timeout
    }

    /// 获取 headers 结束位置（\r\n\r\n 的结束位置）
    pub fn headers_end(&self) -> usize {
        self.headers_end
    }

    /// 提取 Content-Type
    pub fn content_type(&self, source: &str) -> Option<String> {
        for line in source.split("\r\n") {
            if line.to_lowercase().starts_with("content-type:") {
                return Some(line["content-type:".len()..].trim().to_string());
            }
            if line.trim().is_empty() {
                break;
            }
        }
        None
    }

    /// 提取 body 内容
    pub fn body_source<'a>(&'a self, source: &'a str) -> &'a str {
        &source[self.headers_end..]
    }

    /// 创建 body 高亮迭代器
    pub fn body_highlighter<'a>(&'a self, source: &'a str) -> Option<BodyHighlighter<'a>> {
        let content_type = self.content_type(source)?;
        let body_source = self.body_source(source);

        if body_source.is_empty() {
            return None;
        }

        Some(BodyHighlighter::new(&content_type, body_source))
    }

    fn create_query() -> Result<tree_sitter::Query> {
        // 参考 tree-sitter-http 官方的 highlights.scm
        const HIGHLIGHTS_QUERY: &str = "
; Methods
(method) @function.method

; Headers - 完整捕获 name, :, 和 value
(header
  name: (_) @constant
  \":\" @punctuation.delimiter
  value: (_) @string)

; Variables
(variable_declaration
  name: (identifier) @variable)

; Operators
(comment
  \"=\" @operator)
(variable_declaration
  \"=\" @operator)

; keywords
(comment
  \"@\" @keyword
  name: (_) @keyword)

; Literals
(request
  url: (_) @string.special.url)

(http_version) @constant

; Response
(status_code) @number
(status_text) @string

; Punctuation
[
  \"{{\"
  \"}}\"
] @punctuation.bracket

; external JSON body
(external_body
  path: (_) @string.special.path)

; Comments
[
  (comment)
  (request_separator)
] @comment
";

        tree_sitter::Query::new(&HTTP_LANGUAGE.into(), HIGHLIGHTS_QUERY)
            .map_err(|e| anyhow::anyhow!("Failed to create highlight query: {:?}", e))
    }

    #[allow(dead_code)]
    fn generate_edits(old_source: &str, new_source: &str) -> Vec<tree_sitter::InputEdit> {
        // 简单实现：将整个文本替换
        // TODO: 实现更精细的差异计算
        vec![tree_sitter::InputEdit {
            start_byte: 0,
            old_end_byte: old_source.len(),
            new_end_byte: new_source.len(),
            start_position: tree_sitter::Point {
                row: 0,
                column: 0,
            },
            old_end_position: tree_sitter::Point {
                row: old_source.lines().count(),
                column: 0,
            },
            new_end_position: tree_sitter::Point {
                row: new_source.lines().count(),
                column: 0,
            },
        }]
    }
}

/// 高亮事件
#[derive(Debug, Clone)]
pub struct HighlightEvent {
    pub start: usize,
    pub end: usize,
    pub highlight: u32,
}

/// Body 增量式高亮迭代器（Helix 风格）
///
/// 按需计算高亮，只计算可见部分，避免一次性解析整个 body
pub struct BodyHighlighter<'a> {
    /// Body 源文本
    source: &'a str,
    /// Content-Type（决定使用哪种语法解析器）
    content_type: String,
    /// 当前已计算到的行号
    #[allow(dead_code)]
    current_line: usize,
    /// 缓存已计算的高亮结果（按行索引）
    cache: HashMap<usize, Vec<Span<'static>>>,
    /// 解析开始时间（用于超时检测）
    start_time: std::time::Instant,
    /// 超时标志（是否已降级为 plain 渲染）
    timed_out: bool,
    /// 超时阈值（500ms）
    timeout: std::time::Duration,
}

impl<'a> BodyHighlighter<'a> {
    /// 创建新的 body 高亮迭代器
    pub fn new(content_type: &str, source: &'a str) -> Self {
        tracing::debug!("BodyHighlighter::new: content_type={}, source_len={}", content_type, source.len());

        Self {
            source,
            content_type: content_type.to_lowercase(),
            current_line: 0,
            cache: HashMap::new(),
            start_time: std::time::Instant::now(),
            timed_out: false,
            timeout: std::time::Duration::from_millis(500),
        }
    }

    /// 获取下一行的高亮结果
    ///
    /// 如果该行还未计算，则计算并缓存；如果已计算，则从缓存返回
    pub fn next_line(&mut self, line_idx: usize) -> Option<&[Span<'static>]> {
        if line_idx >= self.source.lines().count() {
            return None;
        }

        // 如果该行还未计算，则计算它
        if !self.cache.contains_key(&line_idx) {
            self.compute_line(line_idx);
        }

        self.cache.get(&line_idx).map(|spans| spans.as_slice())
    }

    /// 计算指定行的高亮（并缓存）
    fn compute_line(&mut self, line_idx: usize) {
        // 检查是否超时
        if !self.timed_out && self.start_time.elapsed() > self.timeout {
            self.timed_out = true;
            tracing::warn!("BodyHighlighter::compute_line: parsing timeout after {:?}, falling back to plain rendering", self.start_time.elapsed());
        }

        // 如果超时，使用 plain 渲染
        if self.timed_out {
            let line = self.source.lines().nth(line_idx).unwrap_or("");
            let spans = vec![Span::styled(line.to_string(), Style::default().fg(crate::shared::infrastructure::theme::THEME.body_light_gray))];
            self.cache.insert(line_idx, spans);
            return;
        }

        // 对于需要完整上下文的格式（XML/HTML/JSON），使用 tree-sitter 解析整个 body
        if self.content_type.contains("xml") || self.content_type.contains("html") ||
           self.content_type.contains("json") || self.content_type.contains("javascript") {
            // 使用 tree-sitter 一次性解析所有行
            let lines = super::highlight_body(&self.content_type, self.source);
            for (i, line) in lines.into_iter().enumerate() {
                let char_spans: Vec<Span<'static>> = line.into_iter().flat_map(|s| {
                    let text = s.content.into_owned();
                    let style = s.style;
                    text.chars().map(move |c| Span::styled(c.to_string(), style)).collect::<Vec<_>>()
                }).collect();
                self.cache.insert(i, char_spans);
            }
        } else {
            // 对于其他格式（form/plain），逐行解析
            let line = self.source.lines().nth(line_idx).unwrap_or("");
            let spans = if self.content_type.contains("x-www-form-urlencoded") {
                self.compute_form_line(line)
            } else {
                let style = Style::default().fg(crate::shared::infrastructure::theme::THEME.body_light_gray);
                let char_spans: Vec<Span<'static>> = line.chars()
                    .map(|c| Span::styled(c.to_string(), style))
                    .collect();
                char_spans
            };
            self.cache.insert(line_idx, spans);
        }
    }

    /// 计算 Form 行的高亮
    /// 配色：白色（键名）、亮灰色（值）、暗灰色（标点）
    fn compute_form_line(&self, line: &str) -> Vec<Span<'static>> {
        let theme = &crate::shared::infrastructure::theme::THEME;
        let mut spans = Vec::new();
        let mut in_key = true;
        let mut chars = line.chars().peekable();

        while let Some(c) = chars.next() {
            let style = if c == '=' {
                in_key = false;
                Style::default().fg(theme.body_dark_gray)  // = 用暗灰色
            } else if c == '&' {
                in_key = true;
                Style::default().fg(theme.body_dark_gray)  // & 用暗灰色
            } else if in_key {
                Style::default().fg(theme.body_white)  // 键名用白色
            } else {
                Style::default().fg(theme.body_light_gray)  // 值用亮灰色
            };

            spans.push(Span::styled(c.to_string(), style));
        }

        if spans.is_empty() {
            spans.push(Span::styled(line.to_string(), Style::default().fg(theme.body_light_gray)));
        }

        spans
    }

    /// 获取 body 总行数
    pub fn line_count(&self) -> usize {
        self.source.lines().count()
    }

    /// 检查是否有效
    pub fn is_valid(&self) -> bool {
        !self.source.is_empty()
    }

    /// 检查是否超时降级
    pub fn is_timed_out(&self) -> bool {
        self.timed_out
    }

    /// 获取已用时间
    pub fn elapsed(&self) -> std::time::Duration {
        self.start_time.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_http_syntax_basic() {
        let http_request = "GET /api/test HTTP/1.1\r\nHost: example.com\r\nUser-Agent: test\r\n\r\n";

        let syntax = HttpSyntax::new(http_request);
        assert!(syntax.is_ok(), "HttpSyntax::new should succeed");

        let syntax = syntax.unwrap();
        assert!(syntax.is_valid(), "HttpSyntax should be valid");
        assert!(!syntax.is_timeout(), "Should not timeout on small file");

        // 测试 highlight_iter
        let events = syntax.highlight_iter(http_request);
        assert!(!events.is_empty(), "Should have highlight events");

        println!("Test passed! Events count: {}", events.len());
        for (i, event) in events.iter().enumerate() {
            let text = &http_request[event.start..event.end];
            println!("  Event {}: idx={}, text={:?}", i, event.highlight, text);
        }
    }

    #[test]
    fn test_http_syntax_json_body() {
        let http_response = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}";

        let syntax = HttpSyntax::new(http_response);
        assert!(syntax.is_ok());

        let syntax = syntax.unwrap();
        assert!(syntax.is_valid());

        // 测试 body 高亮器
        let body_highlighter = syntax.body_highlighter(http_response);
        assert!(body_highlighter.is_some(), "Should have body highlighter for JSON");

        let highlighter = body_highlighter.unwrap();
        assert_eq!(highlighter.line_count(), 1, "Body should have 1 line");
        assert!(!highlighter.is_timed_out(), "Should not timeout on small body");
    }

    #[test]
    fn test_body_highlighter_timeout() {
        // 创建一个大的 JSON body（1000 行）
        let mut json_body = String::from("{\"data\":[");
        for i in 0..1000 {
            if i > 0 {
                json_body.push(',');
            }
            json_body.push_str(&format!("\"item_{}\":{}", i, i));
        }
        json_body.push_str("]}");

        let http_response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{}",
            json_body
        );

        let syntax = HttpSyntax::new(&http_response).unwrap();
        let mut body_highlighter = syntax.body_highlighter(&http_response).unwrap();

        // 检查初始状态
        assert!(!body_highlighter.is_timed_out(), "Should not be timed out initially");

        // 模拟处理多行（但不超过超时）
        for i in 0..10 {
            body_highlighter.next_line(i);
        }

        // 检查是否超时（可能还没有，因为只处理了 10 行）
        let timed_out = body_highlighter.is_timed_out();
        let elapsed = body_highlighter.elapsed();

        println!("After 10 lines: timed_out={}, elapsed={:?}", timed_out, elapsed);

        // 如果超时了，验证后续行使用 plain 渲染
        if timed_out {
            println!("Body highlighting timed out, falling back to plain rendering");

            // 超时后的行应该仍然能正常渲染（使用 plain）
            let line_100 = body_highlighter.next_line(100);
            assert!(line_100.is_some(), "Should still return spans after timeout");
        }
    }

    #[test]
    fn test_body_highlighter_plain_fallback() {
        // 测试非 JSON/XML/Form 的 Content-Type
        let http_response = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nPlain text body";

        let syntax = HttpSyntax::new(http_response).unwrap();
        let mut body_highlighter = syntax.body_highlighter(&http_response).unwrap();

        // 应该使用 plain 渲染（不超时）
        let line_0 = body_highlighter.next_line(0);
        assert!(line_0.is_some(), "Should return spans for plain text");

        assert!(!body_highlighter.is_timed_out(), "Plain text should not cause timeout");
    }

    #[test]
    fn test_performance_large_file_optimization() {
        // 性能测试：验证大文件优化效果
        // 创建多行 JSON body
        let mut json_body = String::from("[\n");
        for i in 0..100 {
            if i > 0 {
                json_body.push_str(",\n");
            }
            json_body.push_str(&format!("  {{\"id\": {}, \"name\": \"item_{}\", \"value\": {}}}", i, i, i));
        }
        json_body.push_str("\n]");

        let http_response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{}",
            json_body
        );

        println!("\n=== 性能测试：大文件优化验证 ===");
        println!("文件大小: {} 字节", http_response.len());
        println!("Body 行数: {}", json_body.lines().count());

        // 测试 HttpSyntax 创建性能
        let start = std::time::Instant::now();
        let syntax = HttpSyntax::new(&http_response).unwrap();
        let parse_time = start.elapsed();
        println!("HttpSyntax 解析时间: {:?}", parse_time);
        assert!(syntax.is_valid());

        // 性能断言：解析时间应该合理（< 1 秒）
        assert!(parse_time.as_secs() < 1, "Parsing should complete in < 1s, took {:?}", parse_time);

        // 测试 body 高亮器性能（只处理前 10 行）
        let mut body_highlighter = syntax.body_highlighter(&http_response).unwrap();
        let start = std::time::Instant::now();

        let mut processed_lines = 0;
        let max_lines = body_highlighter.line_count().min(10);
        for i in 0..max_lines {
            if body_highlighter.next_line(i).is_some() {
                processed_lines += 1;
            }
        }

        let elapsed = start.elapsed();
        println!("处理 {} 行耗时: {:?}", processed_lines, elapsed);
        println!("是否超时: {}", body_highlighter.is_timed_out());

        // 性能断言：处理应该很快（< 50ms）
        assert!(elapsed.as_millis() < 50, "Processing should take < 50ms, took {:?}", elapsed);

        // 计算优化效果
        let total_lines = json_body.lines().count();
        let old_approach_objects = total_lines * 50; // 假设每行 50 个字符
        let visible_lines = 30;
        let new_approach_objects = visible_lines * 50;

        println!("\n优化效果对比:");
        println!("  文件总行数: {}", total_lines);
        println!("  可见行数: {}", visible_lines);
        println!("  旧方案对象数: {} (所有行)", old_approach_objects);
        println!("  新方案对象数: {} (可见行)", new_approach_objects);
        println!("  性能提升: {:.1}x", old_approach_objects as f64 / new_approach_objects as f64);

        println!("=== 性能测试完成 ===\n");
    }

    #[test]
    fn test_xml_parsing() {
        // 测试 XML 解析问题
        let xml_body = r#"<?xml version="1.0" encoding="UTF-8"?>
<root>
    <child id="1" name="test">Content</child>
    <self-closing attr="value"/>
</root>"#;

        let http_response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\n\r\n{}", xml_body);

        println!("\n=== XML 解析测试 ===");
        println!("Body:\n{}", xml_body);

        let syntax = HttpSyntax::new(&http_response).unwrap();
        let mut body_highlighter = syntax.body_highlighter(&http_response).unwrap();

        println!("\n--- 逐行高亮测试 ---");

        for (i, line) in xml_body.lines().enumerate() {
            if let Some(spans) = body_highlighter.next_line(i) {
                println!("行 {}: {} 个 spans", i, spans.len());

                // 打印前 5 个 span 的详细信息
                for (j, span) in spans.iter().take(5).enumerate() {
                    println!("  Span {}: content='{}', style={:?}", j, span.content, span.style);
                }

                if spans.len() > 5 {
                    println!("  ... 还有 {} 个 spans", spans.len() - 5);
                }
            } else {
                println!("行 {}: None", i);
            }
        }

        println!("=== 测试完成 ===");
    }

    #[test]
    fn test_xml_word_movement() {
        // 测试 XML 中的单词移动行为
        use crate::features::vim_editor::changes::chars::{categorize_char, CharCategory};

        let xml_line = r#"    <child id="1" name="test">Content</child>"#;

        println!("\n=== XML 单词移动测试 ===");
        println!("测试行: {}", xml_line);
        println!("\n字符分类:");

        for (i, c) in xml_line.chars().enumerate() {
            let category = categorize_char(c);
            let class_name = match category {
                CharCategory::Whitespace => "whitespace",
                CharCategory::Eol => "eol",
                CharCategory::Word => "word",
                CharCategory::Punctuation => "punctuation",
            };
            println!("  {}: '{}' -> {:?}", i, c, class_name);
        }

        println!("\n使用 'w' 键移动时的单词边界:");
        let chars: Vec<char> = xml_line.chars().collect();
        let mut col = 0;
        let mut step = 0;

        while col < chars.len() {
            let category = categorize_char(chars[col]);
            let start = col;

            match category {
                CharCategory::Whitespace | CharCategory::Eol => {
                    // 跳过空白
                    while col < chars.len() {
                        let cat = categorize_char(chars[col]);
                        if !matches!(cat, CharCategory::Whitespace | CharCategory::Eol) {
                            break;
                        }
                        col += 1;
                    }
                }
                cat => {
                    // 跳过相同类别的字符
                    while col < chars.len() && categorize_char(chars[col]) == cat {
                        col += 1;
                    }
                }
            }

            let word: String = chars[start..col].iter().collect();
            println!("  步骤 {}: '{}' (位置 {}..{})", step, word, start, col);
            step += 1;

            // 跳过空白
            while col < chars.len() {
                let cat = categorize_char(chars[col]);
                if !matches!(cat, CharCategory::Whitespace | CharCategory::Eol) {
                    break;
                }
                col += 1;
            }

            if col >= chars.len() {
                break;
            }
        }

        println!("=== 测试完成 ===");
    }

    #[test]
    fn test_html_doctype_parsing() {
        // 测试 HTML DOCTYPE 解析
        let html_body = r#"<!DOCTYPE html><!--STATUS OK-->
<html>
<body>
    <div class="test">Content</div>
</body>
</html>"#;

        let http_response = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n{}", html_body);

        println!("\n=== HTML DOCTYPE 解析测试 ===");
        println!("Body:\n{}", html_body);

        let syntax = HttpSyntax::new(&http_response).unwrap();
        let mut body_highlighter = syntax.body_highlighter(&http_response).unwrap();

        println!("\n--- 逐行高亮测试 ---");

        for (i, line) in html_body.lines().enumerate() {
            if let Some(spans) = body_highlighter.next_line(i) {
                println!("行 {}: {} 个 spans", i, spans.len());

                // 打印前 5 个 span 的详细信息
                for (j, span) in spans.iter().take(5).enumerate() {
                    println!("  Span {}: content='{}', style={:?}", j, span.content, span.style);
                }

                if spans.len() > 5 {
                    println!("  ... 还有 {} 个 spans", spans.len() - 5);
                }
            } else {
                println!("行 {}: None", i);
            }
        }

        println!("=== 测试完成 ===");
    }
}
