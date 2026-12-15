use super::*;

#[test]
fn clear_domain_only_for_unchanged_target() {
    let dir = tempfile::tempdir().unwrap();
    let file = ConfigFile::path(dir.path());
    let original = "domain = 'shop.test'\n[project]\nname = 'shop'\norg = 'team'\n# keep\n";
    fs::write(&file, original).unwrap();
    let mut project: Project = serde_json::from_value(serde_json::json!({
        "name":"shop", "org":"team", "domain_name":"shop.test", "url":"", "kvdb":[]
    }))
    .unwrap();
    project.path = dir.path().into();
    for (name, org, domain) in [
        ("other", Some("team"), "shop.test"),
        ("shop", None, "shop.test"),
        ("shop", Some("other"), "shop.test"),
        ("shop", Some("team"), "new.test"),
    ] {
        let mut target = project.clone().with_org(org);
        target.name = name.into();
        target.domain_name = Some(domain.into());
        target.clear_domain().unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
    }
    project.clear_domain().unwrap();
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        original.split_once('\n').unwrap().1
    );
}
