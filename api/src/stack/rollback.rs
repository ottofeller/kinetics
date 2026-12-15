pub use super::deploy::Response;
use crate::request::Validate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub name: String,
    pub org: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
}

impl Validate for Request {
    fn validate(&self) -> Option<Vec<String>> {
        if self.version == Some(0) {
            return Some(vec!["Version must be positive".into()]);
        }
        self.name
            .trim()
            .is_empty()
            .then(|| vec!["Project name must not be empty".into()])
    }
}

#[cfg(test)]
mod tests;
