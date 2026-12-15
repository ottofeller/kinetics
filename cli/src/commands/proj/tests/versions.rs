use super::*;

#[test]
fn text_escapes_terminal_controls_without_changing_unicode_or_json() {
    let message = "Релиз 👩‍💻 e\u{301}\x1b[2J\r\n\u{9b}31m\t";
    let version: stack::versions::Version = serde_json::from_value(json!({
        "version": 1, "updated_at": "2026-01-02T03:04:05Z", "message": message
    }))
    .unwrap();
    assert_eq!(
        display_message(version.message.as_deref()),
        "Релиз 👩‍💻 e\u{301}\\u{1b}[2J\\r\\n\\u{9b}31m\\t"
    );
    assert_eq!(json!(version)["message"], message);
}
