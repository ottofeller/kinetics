use crate::{function::Function, project::Project};
use eyre::{WrapErr, bail};
use kinetics_api::stack::deploy::DeploySecrets;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::Path;

const FILENAME: &str = ".env.secrets";
const PREFIX: &str = "KINETICS_SECRET_";

pub struct Secrets;

#[cfg(test)]
mod tests;

impl Secrets {
    /// Read secrets from the `.env.secrets` files found in `dirs`.
    ///
    /// Files are merged in the given order,
    /// so later entries take priority on key conflicts.
    /// Returns `None` when no file is found.
    pub fn from_files(dirs: &[&Path]) -> eyre::Result<Option<HashMap<String, String>>> {
        let mut secrets = None;
        for dir in dirs {
            let path = dir.join(FILENAME);
            // rust_dotenv silently skips open and line read errors.
            let contents = match std::fs::read_to_string(&path) {
                Err(e)
                    if e.kind() == ErrorKind::NotFound
                        && path
                            .symlink_metadata()
                            .is_err_and(|err| err.kind() == ErrorKind::NotFound) =>
                {
                    continue;
                }
                result => result.wrap_err_with(|| format!("Failed to read {}", path.display()))?,
            };
            let values = secrets.get_or_insert_with(HashMap::new);
            for (index, line) in contents.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((key, value)) = line.split_once('=').filter(|(k, _)| !k.trim().is_empty())
                else {
                    bail!("Invalid secret at {}:{}", path.display(), index + 1);
                };
                let value = value.trim();
                let value = value
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .unwrap_or(value);
                values.insert(key.trim().to_owned(), value.to_owned());
            }
        }
        Ok(secrets)
    }

    pub(crate) fn project_files(
        project: &Project,
    ) -> eyre::Result<Option<HashMap<String, String>>> {
        if project.is_ws_root() {
            return Self::from_files(&[&project.path]);
        }
        Self::from_files(&[&project.workspace.root_path, &project.path])
    }

    pub(crate) fn package_files(
        function: &Function,
    ) -> eyre::Result<Option<HashMap<String, String>>> {
        let project = &function.project;
        if !project.is_ws_root() || project.workspace.is_standalone_crate {
            return Ok(None);
        }
        Self::from_files(&[&project.path.join(&function.package_path)])
    }

    pub(crate) fn for_deploy(
        project: &Project,
        functions: &[Function],
    ) -> eyre::Result<DeploySecrets> {
        let mut project = Self::project_files(project)?;
        let env = Self::from_env();
        if !env.is_empty() {
            project.get_or_insert_default().extend(env);
        }

        let mut packages = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for function in functions.iter().filter(|f| f.is_deploying) {
            if seen.insert(&function.package_name)
                && let Some(values) = Self::package_files(function)?
            {
                packages.insert(function.package_name.clone(), values);
            }
        }
        Ok(DeploySecrets { project, packages })
    }

    /// Collect `KINETICS_SECRET_` prefixed environment variables as secrets.
    pub fn from_env() -> HashMap<String, String> {
        log::debug!("Search for {PREFIX} prefixed environment variables.");
        std::env::vars()
            .filter_map(|(prefixed_name, value)| {
                if prefixed_name.starts_with(PREFIX) && prefixed_name != PREFIX {
                    prefixed_name
                        .strip_prefix(PREFIX)
                        .map(|name| (name.to_owned(), value))
                } else {
                    None
                }
            })
            .collect()
    }
}
