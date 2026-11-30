#[test]
fn output_limit_counts_serialized_utf8_bytes() {
    let value = serde_json::json!(["日本語", "\""]);
    let encoded = value.to_string();
    assert_eq!(
        super::encode_comparison(&value, encoded.len()).unwrap(),
        encoded
    );
    assert!(matches!(
        super::encode_comparison(&value, encoded.len() - 1),
        Err(crate::Error::ResourceLimit)
    ));
}
