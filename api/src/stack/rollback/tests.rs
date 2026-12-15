use super::*;
use crate::stack::versions;
use serde_json::json;

#[test]
fn rollback_uses_project_identity_and_returns_a_build_id() {
    let body = json!({"name":"shop", "org":"team", "version":3});
    let request: Request = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(request.validate(), None);
    assert_eq!(serde_json::to_value(request).unwrap(), body);
    assert!(serde_json::from_value::<Response>(json!({"status":"Success"})).is_err());
    assert!(serde_json::from_value::<Response>(json!({"build_id":"tenant:123"})).is_ok());
    assert!(serde_json::from_value::<Request>(json!({"name":"shop","stack":"forged"})).is_err());
    assert!(
        serde_json::from_value::<Request>(json!({"name":"shop","version":0}))
            .unwrap()
            .validate()
            .is_some()
    );
}

#[test]
fn personal_history_accepts_a_page_boundary_but_not_a_manifest_key() {
    let cursor = json!({"generation":"first","before":4});
    let request: versions::Request =
        serde_json::from_value(json!({"name":"shop","cursor":cursor})).unwrap();
    assert_eq!(request.validate(), None);
    assert_eq!(json!(request)["cursor"], cursor);
    assert!(
        serde_json::from_value::<versions::Request>(json!({"name":"shop","cursor":{"before":4}}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<versions::Request>(
            json!({"name":"shop","manifest_key":"foreign"})
        )
        .is_err()
    );
}
