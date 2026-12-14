use super::*;

#[tokio::test]
async fn asynchronous_operations_reject_legacy_success_and_missing_build_ids() {
    let client = Client::unauthenticated();
    for (status, body) in [
        (200, r#"{"message":"Destroyed"}"#),
        (202, r#"{"message":"Destroyed"}"#),
        (202, r#"{"build_id":" "}"#),
    ] {
        let response = http::Response::builder().status(status).body(body).unwrap();
        assert!(
            client
                .wait_for_build(response.into(), "shop".into(), None)
                .await
                .is_err()
        );
    }
}
