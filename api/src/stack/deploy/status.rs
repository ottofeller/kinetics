use crate::request::Validate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
pub struct Request {
    pub name: String,
    pub org: Option<String>,
    pub build_id: String,
}

impl Validate for Request {
    fn validate(&self) -> Option<Vec<String>> {
        let mut errors = Vec::new();
        if self.name.trim().is_empty() {
            errors.push("Invalid \"name\". Must not be empty.".into());
        }
        if !self.build_id.split_once(':').is_some_and(|(project, id)| {
            !project.trim().is_empty() && uuid::Uuid::parse_str(id).is_ok()
        }) {
            errors.push("Invalid \"build_id\". Expected project:uuid.".into());
        }
        (!errors.is_empty()).then_some(errors)
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Response {
    pub status: DeployStatus,
    pub build_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeployStatus {
    InProgress,
    Succeeded,
    Failed,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_requires_a_build_id() {
        assert!(serde_json::from_str::<Request>(r#"{"name":"shop"}"#).is_err());
        assert!(serde_json::from_str::<Response>(r#"{"status":"SUCCEEDED"}"#).is_err());
    }

    #[test]
    fn polling_accepts_a_codebuild_id() {
        let request = Request {
            name: "shop".into(),
            org: None,
            build_id: "deploy-prod:de786e42-c181-4254-9c75-bcb2d1ed3e68".into(),
        };
        assert_eq!(request.validate(), None);
    }
}
