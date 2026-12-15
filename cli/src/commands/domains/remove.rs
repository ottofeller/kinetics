use crate::api::error::ApiError;
use crate::error::Error;
use crate::project::Project;
use crate::runner::{Runnable, Runner};
use crate::writer::Writer;
use eyre::Context;
use kinetics_api::domains::delete::Request;
use kinetics_api::request::Validate;
use serde_json::json;
use std::path::PathBuf;

#[derive(Debug, clap::Args, Clone)]
pub(crate) struct RemoveCommand {
    /// Relative path to the project directory
    #[arg(long)]
    project: Option<PathBuf>,
}

impl Runnable for RemoveCommand {
    fn runner(&self, writer: &Writer) -> impl Runner {
        RemoveRunner {
            command: self.clone(),
            writer,
        }
    }
}

struct RemoveRunner<'a> {
    command: RemoveCommand,
    writer: &'a Writer,
}

impl Runner for RemoveRunner<'_> {
    async fn run(&mut self) -> Result<(), Error> {
        let project = self.project(&self.command.project).await?;
        let client = self.api_client().await?;
        let domain_name = project.domain_name.clone().ok_or_else(|| {
            Error::new(
                "No domain configured",
                Some("kinetics.toml does not contain a domain entry."),
            )
        })?;

        let request = Request {
            project: (&project).into(),
            domain_name: domain_name.clone(),
        };

        if let Some(errors) = request.validate() {
            return Err(Error::new("Validation failed", Some(&errors.join("\n"))));
        }

        if !self.writer.confirm(&format!(
            "Remove domain {} from project {}?",
            domain_name, project.name
        ))? {
            self.writer
                .text(&format!("{}\n", console::style("Canceled").dim().bold()))?;
            return Ok(());
        }

        self.writer.text(&format!(
            "\n{} domain {}...\n\n",
            console::style("Removing").bold(),
            console::style(&domain_name).underlined(),
        ))?;

        let response = client
            .post("/domains/delete")
            .json(&request)
            .send()
            .await
            .wrap_err("Failed to call /domains/delete endpoint")
            .map_err(|e| self.server_error(Some(e.into())))?;

        let result = accept_removal(response, &project).await?;

        self.writer.text(&format!(
            "{} for {}. Cleanup is pending.\n",
            console::style("Domain removal accepted").bold(),
            console::style(&domain_name).underlined(),
        ))?;

        self.writer.json(result)
    }
}

async fn accept_removal(
    response: reqwest::Response,
    project: &Project,
) -> Result<serde_json::Value, Error> {
    if response.status() != reqwest::StatusCode::ACCEPTED {
        return Err(ApiError::from_response(response).await?.into());
    }
    project
        .clear_domain()
        .wrap_err("Domain removal accepted, but failed to update kinetics.toml")?;
    Ok(json!({"success": true, "status": "accepted", "domain": project.domain_name}))
}

#[cfg(test)]
#[path = "tests/remove.rs"]
mod tests;
