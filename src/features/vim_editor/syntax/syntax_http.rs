//! HTTP 语言的 tree-sitter 语法包装
//!
//! 参考 Helix 的设计，为 HTTP 消息提供语法高亮支持

use anyhow::Result;
use tracing;

// tree-sitter HTTP 相关
use tree_sitter_http::LANGUAGE as HTTP_LANGUAGE;
use tree_sitter::StreamingIterator;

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



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_http_syntax_basic() {
        let http_request = "GET /api/test HTTP/1.1\r\nHost: example.com\r\nUser-Agent: test\r\n\r\n";

        let syntax = HttpSyntax::new(http_request);
        assert!(syntax.is_ok(), "HttpSyntax::new should succeed");

        let syntax = syntax.unwrap();
        assert!(syntax.is_valid(), "HttpSyntax should be valid");

        // 测试 highlight_iter
        let events = syntax.highlight_iter(http_request);
        assert!(!events.is_empty(), "Should have highlight events");

        println!("Test passed! Events count: {}", events.len());
        for (i, event) in events.iter().enumerate() {
            let text = &http_request[event.start..event.end];
            println!("  Event {}: idx={}, text={:?}", i, event.highlight, text);
        }
    }
}
