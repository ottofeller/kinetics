use super::*;

#[tokio::test]
async fn polling_error_preserves_the_accepted_build_id_and_cause() {
    // An invalid header makes the status request fail before any network I/O.
    let client = Client::with_token("\n");
    let build_id = "deploy-prod:de786e42-c181-4254-9c75-bcb2d1ed3e68";
    let response = http::Response::builder()
        .status(202)
        .body(serde_json::json!({"build_id": build_id}).to_string())
        .unwrap();

    let report = client
        .wait_for_build(response.into(), "shop".into(), None)
        .await
        .unwrap_err();
    let error = Error::from(report);
    let output = error.to_json().unwrap();

    assert_eq!(output["data"]["build_id"], build_id);
    assert_eq!(output["code"], "deploy_status_unknown");
    assert_eq!(output["data"]["cause"]["message"], "Network request failed");
    let text = error.to_string();
    assert!(text.contains(build_id));
    assert!(text.contains("Network request failed"));
    assert!(!text.contains("Deployment failed"));
}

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
