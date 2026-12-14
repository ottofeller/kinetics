use super::*;
use serde_json::json;

#[test]
fn destroy_uses_only_project_identity_and_returns_a_build_id() {
    let body = json!({"name":"shop", "org":"team"});
    let request: Request = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(request.validate(), None);
    assert_eq!(serde_json::to_value(request).unwrap(), body);
    assert!(serde_json::from_value::<Request>(json!({"name":"shop", "stack":"other"})).is_err());
    assert!(
        serde_json::from_value::<Request>(json!({"name":" "}))
            .unwrap()
            .validate()
            .is_some()
    );
    assert!(serde_json::from_value::<Response>(json!({"message":"Destroyed"})).is_err());
    assert!(serde_json::from_value::<Response>(json!({"build_id":"tenant:123"})).is_ok());
}
