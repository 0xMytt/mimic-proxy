//! TLS 和证书处理模块
//!
//! 借鉴 http-mitm-proxy，实现动态证书生成功能

use serde::{Deserialize, Serialize};

/// 证书和密钥的 DER 编码
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertifiedKeyDer {
    /// 证书的 DER 编码
    pub cert_der: Vec<u8>,
    /// 私钥的 PKCS8 DER 编码
    pub key_der: Vec<u8>,
}

/// 为指定主机生成证书
///
/// # 参数
/// - `host`: 目标主机名
/// - `issuer`: CA 证书签发者
///
/// # 返回
/// 返回生成的证书和密钥的 DER 编码
pub fn generate_cert(
    host: String,
    issuer: &rcgen::Issuer<rcgen::KeyPair>,
) -> Result<CertifiedKeyDer, rcgen::Error> {
    let mut cert_params = rcgen::CertificateParams::new(vec![host.clone()])?;

    // 设置密钥用途
    cert_params
        .key_usages
        .push(rcgen::KeyUsagePurpose::DigitalSignature);

    // 设置扩展密钥用途
    cert_params
        .extended_key_usages
        .push(rcgen::ExtendedKeyUsagePurpose::ServerAuth);
    cert_params
        .extended_key_usages
        .push(rcgen::ExtendedKeyUsagePurpose::ClientAuth);

    // 设置可分辨名称
    cert_params.distinguished_name = {
        let mut dn = rcgen::DistinguishedName::new();
        dn.push(rcgen::DnType::CommonName, host);
        dn
    };

    // 生成密钥对
    let key_pair = rcgen::KeyPair::generate()?;

    // 使用 CA 签发证书
    let cert = cert_params.signed_by(&key_pair, issuer)?;

    Ok(CertifiedKeyDer {
        cert_der: cert.der().to_vec(),
        key_der: key_pair.serialize_der(),
    })
}

/// 创建 CA 证书签发者
///
/// # 返回
/// 返回 CA 证书签发者和 PEM 格式的证书
///
/// # 注意
/// 使用固定的测试密钥，确保每次生成的CA证书都相同
/// 这样开发期间只需要信任一次CA证书
///
/// 参考 Burp Suite 的 CA 证书格式，提高 Windows 兼容性
pub fn create_ca_issuer() -> Result<(rcgen::Issuer<'static, rcgen::KeyPair>, String), rcgen::Error> {
    let mut params = rcgen::CertificateParams::default();

    // 设置完整的可分辨名称（参考 Burp Suite）
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CountryName, rcgen::DnValue::Utf8String("CN".to_string()));
    params.distinguished_name.push(rcgen::DnType::StateOrProvinceName, rcgen::DnValue::Utf8String("Beijing".to_string()));
    params.distinguished_name.push(rcgen::DnType::LocalityName, rcgen::DnValue::Utf8String("Beijing".to_string()));
    params.distinguished_name.push(rcgen::DnType::OrganizationName, rcgen::DnValue::Utf8String("MimicProxy".to_string()));
    params.distinguished_name.push(rcgen::DnType::OrganizationalUnitName, rcgen::DnValue::Utf8String("MimicProxy CA".to_string()));
    params.distinguished_name.push(rcgen::DnType::CommonName, rcgen::DnValue::Utf8String("MimicProxy CA".to_string()));

    // 设置 CA 的密钥用途（包含 Digital Signature）
    params.key_usages = vec![
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::CrlSign,
    ];

    // 标记为 CA
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);

    // 使用固定的 RSA 2048 位密钥（模仿 Burp Suite）
    // 这个密钥是固定的，所以每次生成的CA证书都相同
    const FIXED_KEY_PEM: &str = r#"-----BEGIN PRIVATE KEY-----
MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQCVg+X+v9q6766i
ibhEPd/WE1ns7Xq4znVb/QUAeZnsCO7FhI5q9JWObZTFEM8RYyJEoOWQjiUx5Z7Z
jxEhTEr6WmuYJND3S3ZPzbeNR//+cxZIgWv1oCNK7+eW/H7XKNpQW0a8ITuo32WJ
uaMZuh3dAzCFFIWCYFaxDkdEoP+u59LmxhJyjdxyfLJstDGhuhCtEA8obhBhbDeS
LdWG8L7LFuzm+gs3pL2G/yt3V7YxNRPCOdvgbNkmCgcCItAdmAMv6EYEcNtjYMly
hKCGdfpQfszDMBMcbA+zhSQhsJxZr67TPedS9s9xVdkqbsKWIrQVvjHN2LZ247vZ
P3C75arHAgMBAAECggEACCp0rJ3XLmUvc9pzC+xtMIiiCASjB+Y5bAASU9z7AR8u
cJngGrX9AmhjEFhDVunD0ge6Qf42yIDdVM3cMPtfukinSQn0Ym08AE51+0C2xIjj
QKvWNPYSt2G0PlTQAKRPOBr5brD0odvW9IIFBxSufjGnEWhLhRFfQBBNktFQOuyC
TkKqD7xmzsfuh2FDn59d4IGjoTOsQ1GE6lQBK92kX5ZxPRhJWlSq+jllMGfchiwG
1FYniZ6ACK9qdQuguMjEVF3jah2WHg/ShpcGw6mpzNaRDkuNiHTzZo/mJ9yCEklX
be15KJCvqBpGWroYnQKL4QlvD3RJSxNuY+IQ/4wpQQKBgQDQI1OPFudOif3xNaMv
m7NiCHEYgHnALN2iCFtskZGnodKKHdhaSMky1hFOqISvt9n3d39BrG05hPt8sHMk
1I0cfqMsfFjWgjmQs5zKgQ7bD6plHOfOBAuf700GZpgIeMhSzPYlcrRJNXl98EEa
Flx399wh9a/lGXCvsvlhhmfklwKBgQC35ZC4TZlnM67d332yYVwpnywXBOMXTGnB
8L9TXkJqwO4eihVbffJ6am4GEPpwUuKxFCi1BB+83kVjI8+Vm85QanKmnqu38oNx
UFFB7AGBG1N7kPkVdgkYTnL/qUNyorjLmlxrwtoKBAfzsAOOJc/+Wg7gDVKtE9+P
asJA32RBUQKBgEePHbdgZH44Kzq2+jfwDCh0Ro3p/fH4euqufOBC3BUKKdyajjvc
MnBr8N9eSOAxEZtnVjU6FwNjmSMxdyT+ftWBJJCy38hAVZJObmWhIX5nUGobGgdW
lLiUCaNdun+PJzBwj2Aoo5tX60FFTNyvO3NzoBd85NCbgoalvd+t2iJZAoGAQVzp
SXjbc6EdIGOVi9erKGgZBb2I8fkJBhQKDRnNxZ/5gwVVfgWQMA6wOJvESDRNut8N
cPmcRkdCpnBOEkEk3dRYF/0B0An0ykvf9exqxHbv/1WSExy3Mtp/aXvCK3bG9CdT
fkHtue2g3e7L9LRf72oXK2/Q2Q/dQF6T2PcN7WECgYAYHS8lzL6G/ubaDHeRFkqm
aAJ0NOKsBAoJlr5SWOlyDwHoKtDpktlY37u7YpY92qqVjAsb+K3DaoOsmjmHoHXS
ll5tJqrDMqXMZPTppklJ4q5V5HgdLoO9HuAWwdEE+DRUG+h01S/UEA+rBDZ4crcv
ondSA2scsKpdKPnp7QgJ2A==
-----END PRIVATE KEY-----"#;

    let signing_key = rcgen::KeyPair::from_pem(FIXED_KEY_PEM)?;

    // 自签名证书
    let cert = params.self_signed(&signing_key)?;

    // 获取 PEM 格式的证书
    let cert_pem = cert.pem();

    // 创建签发者
    let issuer = rcgen::Issuer::new(params, signing_key);

    Ok((issuer, cert_pem))
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_ca_issuer() {
        let (issuer, cert_pem) = create_ca_issuer().unwrap();

        // 验证证书 PEM 格式有效
        assert!(cert_pem.contains("BEGIN CERTIFICATE"));
        assert!(cert_pem.contains("END CERTIFICATE"));

        // 使用 CA 签发一个测试证书
        let cert = generate_cert("example.com".to_string(), &issuer).unwrap();
        assert!(!cert.cert_der.is_empty());
        assert!(!cert.key_der.is_empty());
    }

    #[test]
    fn test_generate_cert() {
        let (issuer, _) = create_ca_issuer().unwrap();

        // 为多个域名生成证书
        for host in &["example.com", "test.org", "localhost"] {
            let cert = generate_cert(host.to_string(), &issuer);
            assert!(cert.is_ok(), "Failed to generate cert for {}", host);
        }
    }
}
