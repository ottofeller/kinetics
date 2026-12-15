use super::*;

#[tokio::test]
async fn only_accepted_removal_clears_the_config_and_reports_acceptance() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kinetics.toml");
    let original = "domain = 'shop.test'\n[project]\nname = 'shop'\n";
    std::fs::write(&file, original).unwrap();
    let mut project: Project = serde_json::from_value(json!({
        "name":"shop", "domain_name":"shop.test", "url":"", "kvdb":[]
    }))
    .unwrap();
    project.path = dir.path().into();
    let response = |status: u16| {
        http::Response::builder()
            .status(status)
            .body("{}")
            .unwrap()
            .into()
    };
    for status in [409, 200] {
        assert!(accept_removal(response(status), &project).await.is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    }
    assert_eq!(
        accept_removal(response(202), &project).await.unwrap(),
        json!({"success":true,"status":"accepted","domain":"shop.test"})
    );
    assert_eq!(
        std::fs::read_to_string(file).unwrap(),
        "[project]\nname = 'shop'\n"
    );
}
