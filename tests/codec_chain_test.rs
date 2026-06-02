use mimic::features::codec::{Base64Codec, Rot13Codec, Codec};

#[test]
fn test_encode_chain_rot13_then_base64() {
    let rot13 = Rot13Codec;
    let base64 = Base64Codec;

    let text = "hello world";
    let after_rot13 = rot13.encode(text).unwrap();
    let after_base64 = base64.encode(&after_rot13).unwrap();

    assert_eq!(after_rot13, "uryyb jbeyq");
    assert_eq!(after_base64, "dXJ5eWIgamJleXE=");
}

#[test]
fn test_decode_chain_base64_then_rot13() {
    let rot13 = Rot13Codec;
    let base64 = Base64Codec;

    let encoded = "dXJ5eWIgamJleXE=";
    let after_base64 = base64.decode(encoded).unwrap();
    let after_rot13 = rot13.decode(&after_base64).unwrap();

    assert_eq!(after_rot13, "hello world");
}

#[test]
fn test_encode_chain_roundtrip() {
    let rot13 = Rot13Codec;
    let base64 = Base64Codec;

    let original = "test message 123!";
    let r1 = rot13.encode(original).unwrap();
    let r2 = base64.encode(&r1).unwrap();
    let d1 = base64.decode(&r2).unwrap();
    let d2 = rot13.decode(&d1).unwrap();

    assert_eq!(d2, original);
}
