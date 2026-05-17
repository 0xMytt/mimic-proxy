//! HTTP 工具函数
//!
//! 提供 HTTP 数据包的解压和解析功能

use std::io::Read;
use indexmap::IndexMap;

/// 标准化 headers 的显示顺序
/// 按照 BurpSuite 等 HTTP 代理工具的约定排序
pub fn normalize_headers_order(headers: &mut IndexMap<String, String>) {
    // 定义标准的 header 显示顺序（按重要性）
    const HEADER_ORDER: &[&str] = &[
        // 最重要
        "host",
        "user-agent",
        "accept",
        "accept-encoding",
        "accept-language",
        // 认证和 cookies
        "authorization",
        "cookie",
        "set-cookie",
        // 内容相关
        "content-type",
        "content-length",
        "content-encoding",
        "content-disposition",
        "content-range",
        // 缓存控制
        "cache-control",
        "etag",
        "last-modified",
        "if-modified-since",
        "if-none-match",
        // 连接管理
        "connection",
        "keep-alive",
        "proxy-connection",
        "proxy-authorization",
        "proxy-authenticate",
        // 范围请求
        "range",
        "if-range",
        "accept-ranges",
        // 重定向
        "location",
        "referer",
        // 其他常见头
        "origin",
        "access-control-request-method",
        "access-control-request-headers",
        "access-control-allow-origin",
        "access-control-allow-credentials",
        "access-control-expose-headers",
        "access-control-max-age",
        "upgrade",
        "upgrade-insecure-requests",
        // DNT
        "dnt",
        // 转发相关
        "x-forwarded-for",
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-real-ip",
    ];

    // 创建一个新的有序 map
    let mut sorted = IndexMap::new();

    // 1. 先添加按标准顺序的 headers
    for &key in HEADER_ORDER {
        let key_lower = key.to_lowercase();
        // 查找匹配的 header（不区分大小写）
        for (k, v) in headers.iter() {
            if k.to_lowercase() == key_lower {
                sorted.insert(k.clone(), v.clone());
                break;
            }
        }
    }

    // 2. 再添加其他未在标准列表中的 headers（按原始顺序）
    for (k, v) in headers.iter() {
        let key_lower = k.to_lowercase();
        // 检查是否已经在标准列表中
        let is_standard = HEADER_ORDER.iter()
            .any(|&std| std.to_lowercase() == key_lower);
        if !is_standard {
            sorted.insert(k.clone(), v.clone());
        }
    }

    // 3. 替换原始 headers
    *headers = sorted;
}

/// 解压 gzip 编码的数据
pub fn decompress_gzip(data: &[u8]) -> Option<Vec<u8>> {
    use flate2::read::GzDecoder;
    let mut decoder = GzDecoder::new(data);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed).ok()?;
    Some(decompressed)
}

/// 解压 deflate 编码的数据
pub fn decompress_deflate(data: &[u8]) -> Option<Vec<u8>> {
    use flate2::read::DeflateDecoder;
    let mut decoder = DeflateDecoder::new(data);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed).ok()?;
    Some(decompressed)
}

/// 解压 brotli 编码的数据
pub fn decompress_brotli(data: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = brotli::Decompressor::new(data, 4096);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed).ok()?;
    Some(decompressed)
}

/// 解压 zstd 编码的数据
pub fn decompress_zstd(data: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = zstd::Decoder::new(data).ok()?;
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed).ok()?;
    Some(decompressed)
}

/// 处理 identity 编码（无压缩，直接返回原始数据）
pub fn decompress_identity(data: &[u8]) -> Vec<u8> {
    data.to_vec()
}

/// 根据 Content-Encoding 值自动选择解压方式
pub fn decompress_body(data: &[u8], content_encoding: Option<&str>) -> Vec<u8> {
    let Some(encoding) = content_encoding else {
        return data.to_vec();
    };

    match encoding.trim().to_lowercase().as_str() {
        "identity" | "" => decompress_identity(data),
        e if e.contains("gzip") => decompress_gzip(data).unwrap_or_else(|| data.to_vec()),
        e if e.contains("deflate") => decompress_deflate(data).unwrap_or_else(|| data.to_vec()),
        e if e.contains("br") || e.contains("brotli") => decompress_brotli(data).unwrap_or_else(|| data.to_vec()),
        e if e.contains("zstd") => decompress_zstd(data).unwrap_or_else(|| data.to_vec()),
        _ => data.to_vec(),
    }
}

/// 从 headers 中查找 content-encoding 并解压
pub fn decompress_body_from_headers(body: &[u8], headers: &IndexMap<String, String>) -> Vec<u8> {
    if body.is_empty() {
        return Vec::new();
    }
    let encoding = headers.iter()
        .find(|(k, _)| k.to_lowercase() == "content-encoding")
        .map(|(_, v)| v.as_str());
    decompress_body(body, encoding)
}

/// 将 header 字典序列化为 HTTP 格式字符串
pub fn build_http_header_bytes(headers: &IndexMap<String, String>) -> String {
    let mut buf = String::new();
    for (key, value) in headers {
        buf.push_str(&format!("{}: {}\r\n", key, value));
    }
    buf
}

/// 从编辑器内容（`\n` 换行）重建 hex 视图所需的原始字节和 header 结束位置
pub fn rebuild_hex_from_editor(content: &str) -> (Vec<u8>, usize) {
    let bytes = content.as_bytes().to_vec();
    let header_end = content.find("\n\n").map_or(bytes.len(), |pos| pos + 1);
    (bytes, header_end)
}

/// 解析 HTTP 编辑器内容为 RequestInfo
pub fn parse_http_content(content: &str) -> anyhow::Result<crate::models::RequestInfo> {
    use crate::models::RequestInfo;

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
