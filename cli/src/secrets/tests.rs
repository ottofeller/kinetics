use super::*;
use serde_json::json;
use std::fs;

#[test]
fn partial_deploy_reads_only_selected_packages() {
    let root = tempfile::tempdir().unwrap();
    let mut project: Project = serde_json::from_value(json!({
        "name": "shop", "url": "", "kvdb": []
    }))
    .unwrap();
    project.path = root.path().into();
    project.workspace.root_path = project.path.clone();
    let function = |name: &str, package: &str, is_deploying| Function {
        name: name.into(),
        package_name: package.into(),
        package_path: package.into(),
        is_deploying,
        s3_version_id: None,
        role: kinetics_parser::Role::Cron,
        params: serde_json::from_value(
            json!({"Cron":{"schedule":"rate(1 minute)","environment":{}}}),
        )
        .unwrap(),
        project: project.clone(),
    };
    let mut functions = [
        function("Charge", "payments", true),
        function("Refund", "payments", true),
        function("Send", "mail", false),
    ];
    fs::create_dir_all(root.path().join("mail").join(FILENAME)).unwrap();
    fs::create_dir(root.path().join("payments")).unwrap();
    let path = root.path().join("payments").join(FILENAME);
    let packages = || Secrets::for_deploy(&project, &functions).unwrap().packages;
    assert!(packages().is_empty());
    fs::write(&path, "").unwrap();
    assert_eq!(json!(packages()), json!({"payments": {}}));
    fs::write(&path, "TOKEN=value").unwrap();
    assert_eq!(json!(packages()), json!({"payments": {"TOKEN":"value"}}));
    functions[2].is_deploying = true;
    assert!(Secrets::for_deploy(&project, &functions).is_err());
}

#[test]
fn invalid_input_never_becomes_an_empty_update() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILENAME);
    fs::write(&path, [0xff]).unwrap();
    assert!(Secrets::from_files(&[dir.path()]).is_err());
    fs::write(&path, "A=1\ninvalid-line").unwrap();
    let error = Secrets::from_files(&[dir.path()]).unwrap_err();
    assert!(!error.to_string().contains("invalid-line"));
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(Secrets::from_files(&[dir.path()]).is_err());
}

#[cfg(unix)]
#[test]
fn dangling_member_symlink_prevents_partial_update() {
    let root = tempfile::tempdir().unwrap();
    let member = root.path().join("member");
    fs::create_dir(&member).unwrap();
    fs::write(root.path().join(FILENAME), "A=root").unwrap();
    let path = member.join(FILENAME);
    std::os::unix::fs::symlink("missing", &path).unwrap();

    let error = Secrets::from_files(&[root.path(), &member]).unwrap_err();
    assert!(error.to_string().contains(&path.display().to_string()));
}

#[test]
fn missing_empty_and_overridden_files_are_distinct() {
    let root = tempfile::tempdir().unwrap();
    let member = tempfile::tempdir().unwrap();
    let dirs = &[root.path(), member.path()];
    assert_eq!(Secrets::from_files(dirs).unwrap(), None);
    fs::write(member.path().join(FILENAME), "").unwrap();
    assert_eq!(Secrets::from_files(dirs).unwrap(), Some(HashMap::new()));
    fs::write(root.path().join(FILENAME), "A=root\nB=keep").unwrap();
    fs::write(member.path().join(FILENAME), "# test\nA=\"member=$x\"").unwrap();
    assert_eq!(
        Secrets::from_files(dirs).unwrap().unwrap(),
        HashMap::from([
            ("A".into(), "member=$x".into()),
            ("B".into(), "keep".into())
        ])
    );
}
