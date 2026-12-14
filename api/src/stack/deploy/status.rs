use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
pub struct Request {
    pub name: String,
    pub org: Option<String>,
    pub build_id: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Response {
    pub status: DeployStatus,
    pub build_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeployStatus {
    NotDeployed,
    InProgress,
    Succeeded,
    Failed,
}
