/// 从编辑器内容（`\n` 换行）重建 hex 视图所需的原始字节和 header 结束位置
pub fn rebuild_hex_from_editor(content: &str) -> (Vec<u8>, usize) {
    let bytes = content.as_bytes().to_vec();
    let header_end = content.find("\n\n").map_or(bytes.len(), |pos| pos + 1);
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
