use crate::request::Validate;
use serde::{Deserialize, Serialize};

pub use super::deploy::Response;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub name: String,
    pub org: Option<String>,
}

impl Validate for Request {
    fn validate(&self) -> Option<Vec<String>> {
        self.name
            .trim()
            .is_empty()
            .then(|| vec!["Project name must not be empty".into()])
    }
}

#[cfg(test)]
mod tests;
