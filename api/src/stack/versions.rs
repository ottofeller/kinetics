use crate::request::Validate;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub name: String,
    pub org: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<Cursor>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub generation: String,
    pub before: u32,
}

impl Validate for Request {
    fn validate(&self) -> Option<Vec<String>> {
        self.name
            .trim()
            .is_empty()
            .then(|| vec!["Project name must not be empty".into()])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub versions: Vec<Version>,
    pub next_cursor: Option<Cursor>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    pub version: u32,
    pub updated_at: DateTime<Utc>,
    pub message: Option<String>,
}
