//! HTTP packet specific tests for codec functionality
//!
//! Tests real HTTP request/response scenarios

#[cfg(test)]
mod http_packet_tests {
    use super::super::*;

    /// Sample HTTP POST request with form data
    const HTTP_POST_FORM: &str = "\
POST /login HTTP/1.1\r
Host: example.com\r
Content-Type: application/x-www-form-urlencoded\r
Content-Length: 27\r
\r
username=admin&password=123";

    /// Sample HTTP POST request with JSON body
    const HTTP_POST_JSON: &str = "\
POST /api/users HTTP/1.1\r
Host: api.example.com\r
Content-Type: application/json\r
Content-Length: 23\r
\r
{\"name\":\"test\",\"age\":25}";

    /// Sample HTTP GET request with URL parameters
    const HTTP_GET_PARAMS: &str = "\
GET /search?q=hello world&lang=en HTTP/1.1\r
Host: example.com\r
\r
";

    /// Sample HTTP response
    const HTTP_RESPONSE: &str = "\
HTTP/1.1 200 OK\r
Content-Type: text/html\r
Content-Length: 13\r
\r
<html><body>";

    #[test]
    fn test_url_encode_http_post_form() {
        let codec = UrlCodec;

        // Encode the body part only
        let body = "username=admin&password=123";
        let encoded = codec.encode(body).unwrap();
        assert!(encoded.contains("username%3Dadmin"));

        // Decode it back
        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, body);
    }

    #[test]
    fn test_url_encode_http_get_params() {
        let codec = UrlCodec;

        let params = "q=hello world&lang=en";
        let encoded = codec.encode(params).unwrap();
        assert!(encoded.contains("hello%20world"));

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, params);
    }

    #[test]
    fn test_base64_http_auth() {
        let codec = Base64Codec;

        // HTTP Basic Auth: username:password
        let auth = "admin:secret123";
        let encoded = codec.encode(auth).unwrap();
        assert_eq!(encoded, "YWRtaW46c2VjcmV0MTIz");

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, auth);
    }

    #[test]
    fn test_base64_http_body() {
        let codec = Base64Codec;

        // Base64 encoded request body
        let body = "{\"name\":\"test\",\"age\":25}";
        let encoded = codec.encode(body).unwrap();

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, body);
    }

    #[test]
    fn test_html_encode_http_response() {
        let codec = HtmlCodec;

        let html_body = "<div class='container'>Hello & Welcome</div>";
        let encoded = codec.encode(html_body).unwrap();
        assert!(encoded.contains("&lt;div"));
        assert!(encoded.contains("&amp;"));

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, html_body);
    }

    #[test]
    fn test_hex_encode_http_data() {
        let codec = HexCodec;

        let data = "username=admin&pass=123456";
        let encoded = codec.encode(data).unwrap();

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_rot13_http_obfuscation() {
        let codec = Rot13Codec;

        let text = "secret_message";
        let encoded = codec.encode(text).unwrap();
        assert_eq!(encoded, "frperg_zrffntr");

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, text);
    }

    #[test]
    fn test_preserve_http_line_endings_in_url() {
        let codec = UrlCodec;

        // Test with \r\n line endings (critical for HTTP)
        let input = "line1\r\nline2\r\nline3";
        let encoded = codec.encode(input).unwrap();
        let decoded = codec.decode(&encoded).unwrap();

        // Line endings should be preserved
        assert!(decoded.contains("\r\n"));
        assert_eq!(decoded, input);
    }

    #[test]
    fn test_preserve_http_line_endings_in_base64() {
        let codec = Base64Codec;

        let input = "line1\r\nline2\r\nline3";
        let encoded = codec.encode(input).unwrap();
        let decoded = codec.decode(&encoded).unwrap();

        assert!(decoded.contains("\r\n"));
        assert_eq!(decoded, input);
    }

    #[test]
    fn test_preserve_http_line_endings_in_html() {
        let codec = HtmlCodec;

        let input = "<html>\r\n<body>\r\n<div>Content</div>\r\n</body>\r\n</html>";
        let encoded = codec.encode(input).unwrap();
        let decoded = codec.decode(&encoded).unwrap();

        assert!(decoded.contains("\r\n"));
        assert_eq!(decoded, input);
    }

    #[test]
    fn test_full_http_post_request_url_encoding() {
        let codec = UrlCodec;

        // Full HTTP POST request with URL-encoded body
        let request = "POST /api/login HTTP/1.1\r\n\
Host: example.com\r\n\
Content-Type: application/x-www-form-urlencoded\r\n\
Content-Length: 35\r\n\
\r\n\
username=user@example.com&pass=test";

        // Split into headers and body
        let parts: Vec<&str> = request.split("\r\n\r\n").collect();
        assert_eq!(parts.len(), 2);

        let headers = parts[0];
        let body = parts[1];

        // Encode the body
        let encoded_body = codec.encode(body).unwrap();
        assert!(encoded_body.contains("%40")); // @ becomes %40

        // Decode it back
        let decoded_body = codec.decode(&encoded_body).unwrap();
        assert_eq!(decoded_body, body);
    }

    #[test]
    fn test_http_json_body_with_special_chars() {
        let codec = UrlCodec;

        let json = "{\"email\":\"user@test.com\",\"name\":\"Test User\"}";
        let encoded = codec.encode(json).unwrap();

        // @ and space should be encoded
        assert!(encoded.contains("%40"));
        assert!(encoded.contains("%20"));

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, json);
    }

    #[test]
    fn test_utf16_http_multilingual_content() {
        let codec = Utf16Codec;

        // Multilingual content (Chinese, English, Numbers)
        let content = "用户ID: 123, Name: 测试";
        let encoded = codec.encode(content).unwrap();

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, content);
    }

    #[test]
    fn test_http_cookie_values() {
        let codec = UrlCodec;

        let cookie = "session=abc123; user=john@example.com; lang=zh-CN";
        let encoded = codec.encode(cookie).unwrap();

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, cookie);
    }

    #[test]
    fn test_http_xml_payload() {
        let codec = HtmlCodec;

        let xml = "<?xml version=\"1.0\"?>\r\n<data><value>test &amp; more</value></data>";
        let encoded = codec.encode(xml).unwrap();

        // XML special chars should be escaped
        assert!(encoded.contains("&lt;?xml"));
        assert!(encoded.contains("&lt;data"));

        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, xml);
    }
}
