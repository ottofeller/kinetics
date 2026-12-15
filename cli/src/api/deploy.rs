use super::{client::Client, error::ApiError};
use crate::error::Error;
use kinetics_api::stack::deploy::{self, status, status::DeployStatus};
use kinetics_api::stack::{destroy, rollback, versions};
use reqwest::StatusCode;
use tokio::time::{Duration, sleep, timeout};

#[cfg(test)]
#[path = "tests/deploy.rs"]
mod tests;

impl Client {
    pub(crate) async fn rollback(&self, request: rollback::Request) -> eyre::Result<()> {
        let result = self
            .post("/projects/rollback")
            .json(&request)
            .send()
            .await?;
        self.wait_for_build(result, request.name, request.org).await
    }

    pub(crate) async fn versions(
        &self,
        mut request: versions::Request,
    ) -> eyre::Result<Vec<versions::Version>> {
        let mut versions = Vec::new();
        loop {
            let page: versions::Response = self.request("/projects/versions", &request).await?;
            versions.extend(page.versions);
            let Some(next) = page.next_cursor else {
                return Ok(versions);
            };
            eyre::ensure!(
                next.before > 1
                    && request.cursor.as_ref().is_none_or(|cursor| {
                        next.generation == cursor.generation && next.before < cursor.before
                    }),
                "Invalid versions cursor"
            );
            request.cursor = Some(next);
        }
    }

    pub(crate) async fn deploy(&self, request: deploy::Request) -> eyre::Result<()> {
        let result = self.post("/deploy").json(&request).send().await?;
        if request.is_hotswap {
            return if result.status() == StatusCode::OK {
                Ok(())
            } else {
                Err(ApiError::from_response(result).await?.into())
            };
        }
        self.wait_for_build(result, request.project.name, request.project.org)
            .await
    }

    pub(crate) async fn destroy(&self, request: destroy::Request) -> eyre::Result<()> {
        let result = self.post("/projects/destroy").json(&request).send().await?;
        self.wait_for_build(result, request.name, request.org).await
    }

    async fn wait_for_build(
        &self,
        result: reqwest::Response,
        name: String,
        org: Option<String>,
    ) -> eyre::Result<()> {
        if result.status() != StatusCode::ACCEPTED {
            return Err(ApiError::from_response(result).await?.into());
        }
        let deploy::Response { build_id } = result.json().await?;
        eyre::ensure!(!build_id.trim().is_empty(), "Missing deployment build ID");
        let query = status::Request {
            name,
            org,
            build_id,
        };
        timeout(Duration::from_secs(25 * 60), self.wait_for_deploy(&query))
            .await
            .map_err(|_| {
                unknown_build_status(
                    &query.build_id,
                    Error::new("Timed out waiting for deployment", None),
                )
            })?
    }

    async fn wait_for_deploy(&self, query: &status::Request) -> eyre::Result<()> {
        loop {
            let response: status::Response = self
                .request("/deploy/status", query)
                .await
                .map_err(|cause| unknown_build_status(&query.build_id, cause))?;
            eyre::ensure!(
                response.build_id == query.build_id,
                unknown_build_status(&query.build_id, Error::new("Unexpected build ID", None))
            );
            match response.status {
                DeployStatus::InProgress => sleep(Duration::from_secs(3)).await,
                DeployStatus::Succeeded => return Ok(()),
                DeployStatus::Failed => {
                    return Err(Error::new("Deployment failed", Some(&response.build_id))
                        .with_code("deploy_failed")
                        .with_data(serde_json::json!({"build_id": response.build_id}))
                        .into());
                }
            }
        }
    }
}

fn unknown_build_status(build_id: &str, cause: Error) -> Error {
    let reason = match &cause {
        // Generic retry advice is unsafe once the build has been accepted.
        Error::Cli { message, .. } => message,
        Error::Api(error) => &error.to_string(),
    };
    Error::new(
        &format!("Status of build {build_id} is unknown. The build may still be running."),
        Some(reason),
    )
    .with_code("deploy_status_unknown")
    .with_data(serde_json::json!({"build_id": build_id, "cause": cause}))
}
