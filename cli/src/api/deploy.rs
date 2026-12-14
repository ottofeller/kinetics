use super::{client::Client, error::ApiError};
use crate::error::Error;
use kinetics_api::stack::deploy::{self, status, status::DeployStatus};
use reqwest::StatusCode;
use tokio::time::{Duration, sleep, timeout};

impl Client {
    pub(crate) async fn deploy(&self, request: deploy::Request) -> eyre::Result<()> {
        let result = self.post("/deploy").json(&request).send().await?;
        match result.status() {
            StatusCode::OK if request.is_hotswap => return Ok(()),
            StatusCode::ACCEPTED if !request.is_hotswap => {}
            _ => return Err(ApiError::from_response(result).await?.into()),
        }

        let deploy::Response { build_id } = result.json().await?;
        eyre::ensure!(!build_id.is_empty(), "Missing deployment build ID");
        let query = status::Request {
            name: request.project.name,
            org: request.project.org,
            build_id: Some(build_id.clone()),
        };
        timeout(Duration::from_secs(25 * 60), self.wait_for_deploy(&query))
            .await
            .map_err(|_| eyre::eyre!("Timed out waiting for deployment {build_id}"))?
    }

    async fn wait_for_deploy(&self, query: &status::Request) -> eyre::Result<()> {
        loop {
            let response: status::Response = self.request("/deploy/status", query).await?;
            eyre::ensure!(response.build_id == query.build_id, "Unexpected build ID");
            match response.status {
                DeployStatus::InProgress => sleep(Duration::from_secs(3)).await,
                DeployStatus::Succeeded => return Ok(()),
                DeployStatus::Failed => {
                    return Err(
                        Error::new("Deployment failed", response.build_id.as_deref())
                            .with_code("deploy_failed")
                            .with_data(serde_json::json!({"build_id": response.build_id}))
                            .into(),
                    );
                }
                DeployStatus::NotDeployed => eyre::bail!("Deployment not found"),
            }
        }
    }
}
