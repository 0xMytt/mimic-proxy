use indexmap::IndexMap;
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};

/// Characters invalid in URI path that should be percent-encoded
const INVALID_PATH_CHARS: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'\\')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'|');

/// 从编辑器内容（`\n` 换行）重建 hex 视图所需的原始字节和 header 结束位置
pub fn rebuild_hex_from_editor(content: &str) -> (Vec<u8>, usize) {
    let bytes = content.as_bytes().to_vec();
    let header_end = content.find("\n\n").map_or(bytes.len(), |pos| pos + 1);
    (bytes, header_end)
}

/// 构建 HTTP 请求的原始字节（用于 hex 视图）
pub fn build_http_request_bytes(
    method: &str,
    path: &str,
    query_string: &str,
    http_version: &str,
    headers: &IndexMap<String, String>,
    body: &[u8],
) -> (Vec<u8>, usize) {
    let query_part = if query_string.is_empty() {
        String::new()
    } else {
        format!("?{}", query_string)
    };
    let request_url = format!("{}{}", path, query_part);
    let request_line = format!("{} {} HTTP/{}\r\n", method, request_url, http_version);
    let header_bytes = crate::shared::http_utils::headers::build_http_header_bytes(headers);
    let line_and_headers = format!("{}{}\r\n", request_line, header_bytes);
    let header_end = line_and_headers.len();
    let mut bytes = line_and_headers.into_bytes();
    bytes.extend_from_slice(body);
    (bytes, header_end)
}

/// 构建 HTTP 响应的原始字节（用于 hex 视图）
pub fn build_http_response_bytes(
    status: u16,
    status_text: &str,
    http_version: &str,
    headers: &IndexMap<String, String>,
    body: &[u8],
) -> (Vec<u8>, usize) {
    let status_line = format!("HTTP/{} {} {}\r\n", http_version, status, status_text);
    let header_bytes = crate::shared::http_utils::headers::build_http_header_bytes(headers);
    let line_and_headers = format!("{}{}\r\n", status_line, header_bytes);
    let header_end = line_and_headers.len();
    let mut bytes = line_and_headers.into_bytes();
    bytes.extend_from_slice(body);
    (bytes, header_end)
}

/// 解析 HTTP 编辑器内容为 RequestInfo
pub fn parse_http_content(content: &str) -> anyhow::Result<crate::shared::models::RequestInfo> {
    use crate::shared::models::RequestInfo;

    let mut lines = content.lines();
    let request_line = lines.next()
        .ok_or_else(|| anyhow::anyhow!("Empty request content"))?;

    let parts: Vec<&str> = request_line.splitn(3, ' ').collect();
    if parts.len() < 2 {
        return Err(anyhow::anyhow!("Invalid request line: {}", request_line));
    }
    let method = parts[0].to_string();
    let mut url = parts[1].to_string();

    let mut headers = indexmap::IndexMap::new();
    let mut body_start = false;
    let mut body_lines = Vec::new();

    for line in lines {
        if body_start {
            body_lines.push(line.to_string());
            continue;
        }
        if line.is_empty() {
            body_start = true;
            continue;
        }
        if let Some(colon_pos) = line.find(':') {
            let name = line[..colon_pos].trim().to_lowercase();
            let value = line[colon_pos + 1..].trim().to_string();
            headers.insert(name, value);
        }
    }

    if !url.starts_with("http://") && !url.starts_with("https://") {
        // Percent-encode invalid characters in the path before assembly
        url = utf8_percent_encode(&url, INVALID_PATH_CHARS).to_string();
        if let Some(host) = headers.get("host") {
            let scheme = "http";
            url = format!("{}://{}{}", scheme, host, url);
        } else {
            return Err(anyhow::anyhow!("Cannot determine URL: missing Host header"));
        }
    }

    let body = body_lines.join("\n").into_bytes();
    let request_id = uuid::Uuid::new_v4().to_string();

    Ok(RequestInfo::new(request_id, method, url)
        .with_headers(headers)
        .with_body(body))
}
