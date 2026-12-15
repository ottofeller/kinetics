mod cache;
mod config_file;
#[cfg(test)]
#[path = "project/tests/domain.rs"]
mod domain_tests;
mod functions;
pub(crate) mod workspace;

use crate::api::client::Client;
use crate::api::error::ApiError;
use crate::config::build_config;
use crate::config::deploy::DeployConfig;
use crate::envs::Envs;
use crate::error::Error;
use crate::function::Function;
use crate::project::workspace::Workspace;
use crate::secrets::Secrets;
use cache::Cache;
use config_file::ConfigFile;
use eyre::WrapErr;
use kinetics_api::projects::{Kvdb, ProjectInfo};
use kinetics_api::request::{Validate, to_log_safe_string_pretty};
use kinetics_api::stack;
use kinetics_parser::Package;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Table, value};

/// Managing user's project
///
/// Used for handling configuration and calling relevant APIs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    #[serde(skip)]
    pub path: PathBuf,

    #[serde(skip)]
    pub workspace: Workspace,

    /// Project name (used as a prefix for all resources)
    pub name: String,

    /// URL of the project, e.g. https://project-name.kinetics.app
    pub url: String,

    /// KVDBs to be created
    pub kvdb: Vec<Kvdb>,

    pub observability: Option<Observability>,

    /// Custom domain name for the project
    pub domain_name: Option<String>,
    /// Org is optional and set in kinetics.toml
    pub org: Option<String>,
}

/// Project's settings for observability
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observability {
    pub dd_api_key: String,
}

impl Project {
    pub fn with_org(mut self, org: Option<&str>) -> Self {
        self.org = org.map(|o| o.to_string());
        self
    }

    /// Validate workspace rules for kinetics and returns relevant config.
    ///
    /// 1️⃣ Special case - standalone crate - deploy it anyway (with config or without).
    ///
    /// | root config | cwd config | other members | cwd == root? | result
    /// |-------------|------------|---------------|--------------|-------
    /// | 2️⃣ yes      | yes        | no            | no           | error, no config in root and members at the same time
    /// | 2️⃣ yes      | yes        | yes           | yes          | error, no config in root and members at the same time
    /// | 2️⃣ yes      | yes        | yes           | no           | error, no config in root and members at the same time
    /// | 2️⃣ yes      | no         | yes           | no           | error, no config in root and members at the same time
    /// | 3️⃣ yes      | no         | no            | yes          | deploy workspace, root config
    /// | 3️⃣ yes      | no         | no            | no           | deploy workspace, root config
    /// | 4️⃣ no       | no         | no            | yes          | ok, but this path eventually fails on pulling name from root Cargo.toml
    /// | 4️⃣ no       | no         | no            | no           | deploy member, Cargo.toml name
    /// | 5️⃣ no       | no         | yes           | yes          | error, use --project
    /// | 5️⃣ no       | no         | yes           | no           | error, use --project
    /// | 6️⃣ no       | yes        | no            | no           | deploy member, cwd config
    /// | 6️⃣ no       | yes        | yes           | no           | deploy member, cwd config
    fn config(ws: &Workspace, path: &Path) -> eyre::Result<ConfigFile> {
        // 1. Standalone crate
        if ws.is_standalone_crate {
            return ConfigFile::from_path(path);
        }

        let workspace_config_exists = ConfigFile::exists(&ws.root_path);
        let no_member_configs = ws
            .packages
            .iter()
            .filter(|pkg| ConfigFile::exists(&ws.root_path.join(&pkg.relative_path)))
            .count()
            == 0;
        // 2. Error on config present in root and members
        if workspace_config_exists && !no_member_configs {
            eyre::bail!(
                "Workspace is not allowed to have `kinetics.toml` within its root and within its members at the same time."
            );
        }

        // 3. Root config
        if workspace_config_exists {
            return ConfigFile::from_path(&ws.root_path);
        }

        // 4. No configs - deploy the cwd crate (either root or member)
        if no_member_configs {
            return ConfigFile::from_path(path);
        }

        // 5. Call from root or member without config
        if ws.root_path == path || !ConfigFile::exists(path) {
            eyre::bail!(
                "Current folder is not a kinetics project. From the workspace root point to a folder with kinetics.toml with --project argument"
            );
        }

        // 6. Call from member with config
        ConfigFile::from_path(path)
    }

    /// Creates a new project instance by reading `kinetics.toml` from a given file `path`
    ///
    /// Returns default config if kinetics.toml does not exist. In that case the name will be taken
    /// from the ` Cargo.toml ` file in the same path
    pub fn from_path(path: PathBuf) -> eyre::Result<Self> {
        let workspace = Workspace::from_path(&path)?;
        let config = Self::config(&workspace, &path)?;

        Ok(Self {
            path: config.path,
            name: config.project.name.clone(),
            url: String::new(),
            kvdb: config.kvdb.clone(),
            observability: config.observability.as_ref().map(|observability| {
                // Read DataDog API key from env, it's not safe to store it in kinetics config file
                let dd_api_key = std::env::var(&observability.dd_api_key_env).unwrap_or_default();
                Observability { dd_api_key }
            }),
            domain_name: config.domain.clone(),
            org: config.project.org.clone(),
            workspace,
        })
    }

    /// Whether the project is a whole workspace rather than one of its members.
    ///
    /// The comparison decides how the project relates to its workspace:
    /// a root project covers every member (deploying, parsing, secrets scoping),
    /// while a member project covers only its own package.
    pub fn is_ws_root(&self) -> bool {
        self.path == self.workspace.root_path
    }

    /// Whether the package's sources belong to this project.
    ///
    /// A root project covers every member,
    /// a member project only its own package.
    pub fn is_in_project(&self, package: &Package) -> bool {
        self.workspace.is_standalone_crate
            || self.is_ws_root()
            || self.workspace.root_path.join(&package.relative_path) == self.path
    }

    /// Get project by name, with automatic cache management.
    ///
    /// Returns an error if the API request fails or if there are filesystem issues
    /// with reading/writing the cache.
    pub async fn fetch_one(name: &str, org: Option<&str>) -> eyre::Result<Self> {
        let cache = Cache::new(org).await?;

        cache
            .get(name)
            .wrap_err("Failed to load project information")
    }

    /// Get a list of projects created by user
    ///
    /// Returns an error if the API request fails or if there are filesystem issues
    /// with reading/writing the cache.
    pub async fn fetch_all(org: Option<&str>) -> eyre::Result<Vec<Self>> {
        Cache::new(org)
            .await
            .map(|cache| cache.projects.into_values().collect())
    }

    pub fn clear_cache() -> eyre::Result<()> {
        Cache::clear()
    }

    pub async fn destroy(&self) -> eyre::Result<()> {
        Client::new(false)
            .await?
            .destroy(stack::destroy::Request {
                name: self.name.clone(),
                org: self.org.clone(),
            })
            .await
    }

    /// A custom deployment can return false when nothing changed.
    pub async fn deploy(
        &self,
        client: &Client,
        functions: &[Function],
        is_hotswap: bool,
        is_partial: bool,
        deploy_config: Option<&dyn DeployConfig>,
        version_message: Option<String>,
    ) -> eyre::Result<bool> {
        let mut secrets = if self.is_ws_root() {
            // A workspace-root project keeps root secrets only,
            // while member secrets reside in functions (see Function::new).
            Secrets::from_files(&[&self.workspace.root_path])
        } else {
            // A member project or standalone crate
            // merges root and member secrets into the project section.
            Secrets::from_files(&[&self.workspace.root_path, &self.path])
        }
        .unwrap_or_default();
        secrets.extend(Secrets::from_env());

        if let Some(config) = deploy_config {
            return config.deploy(self, secrets, functions).await;
        }

        let request = stack::deploy::Request {
            is_hotswap,
            is_partial,
            secrets,
            version_message,
            functions: functions
                .iter()
                .map(|f| f.into())
                .collect::<Vec<stack::deploy::FunctionRequest>>(),
            project: self.into(),
        };

        if let Some(errors) = request.validate() {
            return Err(Error::new("Validation failed", Some(&errors.join("\n"))).into());
        }

        log::debug!(
            "Sending request to deploy:\n{}",
            to_log_safe_string_pretty(&request)?
        );

        client.deploy(request).await?;
        Ok(true)
    }

    pub async fn status(&self) -> eyre::Result<stack::status::Response> {
        let client = Client::new(false).await?;

        let result = client
            .post("/stack/status")
            .json(&stack::status::Request {
                name: self.name.to_owned(),
                project: self.into(),
            })
            .send()
            .await?;

        if !result.status().is_success() {
            return Err(ApiError::from_response(result).await?.into());
        }

        result
            .json()
            .await
            .wrap_err(Error::new("Server error", Some("Try again later.")))
    }

    /// Make sure URL is properly formatted
    ///
    /// For example API Gateway are case sensitive.
    pub fn url(&self) -> String {
        self.url.to_lowercase()
    }

    /// Globally applied env vars sourced from .env file
    ///
    /// No need to store it in Project props, it's not going to be loaded frequently
    pub fn environment(&self) -> HashMap<String, String> {
        Envs::load()
    }

    pub(crate) fn clear_domain(&self) -> eyre::Result<()> {
        if self.domain_name.is_none() {
            return Ok(());
        }
        // A build can outlive a local project or domain change.
        let path = ConfigFile::path(&self.path);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let config = ConfigFile::parse(&self.path, &text)?;
        if config.project.name == self.name
            && config.project.org == self.org
            && config.domain == self.domain_name
        {
            let mut doc = text.parse::<DocumentMut>()?;
            doc.remove("domain");
            fs::write(path, doc.to_string()).wrap_err("Failed to clear domain in kinetics.toml")?;
        }
        Ok(())
    }

    /// Write the current project config to config file
    pub fn write_config(&self) -> eyre::Result<()> {
        let config_path = ConfigFile::path(&self.path);

        let mut doc = if config_path.exists() {
            fs::read_to_string(&config_path)
                .wrap_err("Failed to read kinetics.toml")?
                .parse::<DocumentMut>()
                .wrap_err("Failed to parse kinetics.toml")?
        } else {
            DocumentMut::new()
        };

        // Ensure [project] table exists
        if doc.get("project").is_none() {
            doc["project"] = toml_edit::Item::Table(Table::new());
        }

        // Always write the name
        if !self.name.is_empty() {
            doc["project"]["name"] = value(&self.name);
        }

        // Set or remove org
        match &self.org {
            Some(org) => {
                doc["project"]["org"] = value(org);
            }
            None => {
                if let Some(project) = doc.get_mut("project").and_then(|p| p.as_table_mut()) {
                    project.remove("org");
                }
            }
        }

        match &self.domain_name {
            Some(domain) => {
                doc["domain"] = value(domain);
            }
            None => {
                doc.remove("domain");
            }
        }

        fs::write(&config_path, doc.to_string()).wrap_err("Failed to write kinetics.toml")?;
        Ok(())
    }

    pub fn build_path(&self) -> eyre::Result<PathBuf> {
        Ok(PathBuf::from(build_config()?.kinetics_path).join(&self.name))
    }
}

impl From<ProjectInfo> for Project {
    fn from(value: ProjectInfo) -> Self {
        Self {
            path: PathBuf::new(),
            workspace: Workspace::default(),
            name: value.name,
            url: value.url,
            kvdb: value.kvdb,
            org: value.org,
            observability: None,
            domain_name: None,
        }
    }
}

impl From<&Project> for kinetics_api::project::Project {
    fn from(project: &Project) -> Self {
        Self {
            name: project.name.clone(),
            url: project.url.clone(),
            kvdb: project.kvdb.clone(),
            observability: project.observability.as_ref().map(|observability| {
                kinetics_api::project::Observability {
                    dd_api_key: observability.dd_api_key.clone(),
                }
            }),
            domain_name: project.domain_name.clone(),
            org: project.org.clone(),
        }
    }
}

impl From<Project> for kinetics_api::project::Project {
    fn from(project: Project) -> Self {
        Self::from(&project)
    }
}
