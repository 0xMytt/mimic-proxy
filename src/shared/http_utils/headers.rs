use indexmap::IndexMap;

/// 标准化 headers 的显示顺序
/// 按照 BurpSuite 等 HTTP 代理工具的约定排序
pub fn normalize_headers_order(headers: &mut IndexMap<String, String>) {
    const HEADER_ORDER: &[&str] = &[
        "host",
        "user-agent",
        "accept",
        "accept-encoding",
        "accept-language",
        "authorization",
        "cookie",
        "set-cookie",
        "content-type",
        "content-length",
        "content-encoding",
        "content-disposition",
        "content-range",
        "cache-control",
        "etag",
        "last-modified",
        "if-modified-since",
        "if-none-match",
        "connection",
        "keep-alive",
        "proxy-connection",
        "proxy-authorization",
        "proxy-authenticate",
        "range",
        "if-range",
        "accept-ranges",
        "location",
        "referer",
        "origin",
        "access-control-request-method",
        "access-control-request-headers",
        "access-control-allow-origin",
        "access-control-allow-credentials",
        "access-control-expose-headers",
        "access-control-max-age",
        "upgrade",
        "upgrade-insecure-requests",
        "dnt",
        "x-forwarded-for",
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-real-ip",
    ];

    let mut sorted = IndexMap::new();

    for &key in HEADER_ORDER {
        let key_lower = key.to_lowercase();
        for (k, v) in headers.iter() {
            if k.to_lowercase() == key_lower {
                sorted.insert(k.clone(), v.clone());
                break;
            }
        }
    }

    for (k, v) in headers.iter() {
        let key_lower = k.to_lowercase();
        let is_standard = HEADER_ORDER.iter()
            .any(|&std| std.to_lowercase() == key_lower);
        if !is_standard {
            sorted.insert(k.clone(), v.clone());
        }
    }

    *headers = sorted;
}

/// 将 header 字典序列化为 HTTP 格式字符串
pub fn build_http_header_bytes(headers: &IndexMap<String, String>) -> String {
    let mut buf = String::new();
    for (key, value) in headers {
        buf.push_str(&format!("{}: {}\r\n", key, value));
    }
    buf
}
