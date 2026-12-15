use crate::{request::Validate, stack::deploy::Request};
use serde_json::{Value, json};

fn deploy_request() -> Value {
    json!({
        "is_hotswap": false,
        "is_partial": false,
        "project": {"name": "shop", "url": "", "kvdb": []},
        "secrets": {"packages": {"payments": {"TOKEN": "package-value"}}},
        "functions": [{
            "is_deploying": true,
            "package": "payments",
            "name": "Run",
            "role": "Cron",
            "params": {"Cron": {"schedule": "rate(1 minute)", "environment": {}}},
            "environment": {}
        }]
    })
}

#[test]
fn hotswap_does_not_require_observability_credentials() {
    let mut json = deploy_request();
    json["project"]["observability"] = json!({"dd_api_key": ""});
    json["is_hotswap"] = json!(true);
    let request: Request = serde_json::from_value(json).unwrap();
    assert!(request.validate().is_none());
}

#[test]
fn rejects_missing_deploy_mode() {
    let mut json = deploy_request();
    json.as_object_mut().unwrap().remove("is_partial");
    assert!(serde_json::from_value::<Request>(json).is_err());
}

#[test]
fn rejects_deploy_without_package_identity() {
    let mut json = deploy_request();
    json["functions"][0]
        .as_object_mut()
        .unwrap()
        .remove("package");
    assert!(serde_json::from_value::<Request>(json).is_err());

    let mut json = deploy_request();
    json["functions"][0]["package"] = json!("");
    let request: Request = serde_json::from_value(json).unwrap();
    assert_eq!(
        request.validate().unwrap(),
        ["Invalid function package. Must not be empty."]
    );
}

#[test]
fn deploy_keeps_empty_project_distinct_from_absent_and_packages_out_of_functions() {
    let mut input = deploy_request();
    let mut second = input["functions"][0].clone();
    second["name"] = json!("Refund");
    input["functions"].as_array_mut().unwrap().push(second);
    let mut request: Request = serde_json::from_value(input).unwrap();
    let wire = serde_json::to_value(&request).unwrap();
    assert_eq!(
        wire["secrets"],
        json!({"packages": {"payments": {"TOKEN": "package-value"}}})
    );
    for function in wire["functions"].as_array().unwrap() {
        assert!(function.get("secrets").is_none());
    }

    request.secrets.project = Some(Default::default());
    let wire = serde_json::to_value(request).unwrap();
    assert_eq!(wire["secrets"]["project"], json!({}));
}

#[test]
fn rejects_ambiguous_legacy_secrets() {
    let mut json = deploy_request();
    json["secrets"] = json!({});
    assert!(serde_json::from_value::<Request>(json).is_err());
}
