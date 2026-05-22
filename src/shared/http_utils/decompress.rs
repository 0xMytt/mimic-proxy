use std::io::Read;
use indexmap::IndexMap;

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
