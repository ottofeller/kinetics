use crate::error::Error;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug)]
pub(crate) struct BuildConfig<'a> {
    pub(crate) api_base: &'a str,
    pub(crate) kinetics_path: &'a str,
    pub(crate) credentials_path: &'a str,
    pub(crate) credentials_env: &'a str,
}

static BUILD_CONFIG: OnceLock<BuildConfig> = OnceLock::new();

pub(crate) fn build_config() -> Result<&'static BuildConfig<'static>, Error> {
    let home_dir = std::env::var("HOME").map_err(|_| {
        log::error!("Failed to get $HOME");

        Error::new(
            "$HOME is missing",
            Some("Your shell might not be supported."),
        )
    })?;

    Ok(BUILD_CONFIG.get_or_init(|| {
        let api_base =
            option_env!("KINETICS_API_BASE").unwrap_or("https://backend.kineticscloud.com/");

        let build_path_raw = Path::new(&home_dir).join(".kinetics");

        // Create a static string to avoid referencing temporary value
        let credentials_path = Box::leak(
            build_path_raw
                .join(".credentials")
                .display()
                .to_string()
                .into_boxed_str(),
        );

        let build_path = Box::leak(
            Path::new(&home_dir)
                .join(".kinetics")
                .display()
                .to_string()
                .into_boxed_str(),
        );

        BuildConfig {
            api_base,
            kinetics_path: build_path,
            credentials_path,
            credentials_env: "KINETICS_ACCESS_TOKEN",
        }
    }))
}

pub fn api_url(path: &str) -> String {
    let base = build_config().unwrap().api_base.trim_end_matches('/');
    format!("{base}/{}", path.trim_start_matches('/'))
}

#[test]
fn deploy_route_has_one_separator() {
    let url = reqwest::Url::parse(&api_url("/deploy")).unwrap();
    assert!(url.path().ends_with("/deploy"));
    assert!(!url.path().contains("//"));
}
