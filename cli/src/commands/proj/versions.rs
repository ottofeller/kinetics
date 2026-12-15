use crate::error::Error;
use crate::runner::{Runnable, Runner};
use crate::writer::Writer;
use color_eyre::owo_colors::OwoColorize;
use crossterm::style::Stylize;
use eyre::Context;
use kinetics_api::stack;
use serde_json::json;
use std::path::PathBuf;

#[cfg(test)]
#[path = "tests/versions.rs"]
mod tests;

fn display_message(message: Option<&str>) -> String {
    let Some(message) = message else {
        return "No message".dimmed().to_string();
    };
    let mut text = String::with_capacity(message.len());
    for ch in message.chars() {
        if ch.is_control() {
            text.extend(ch.escape_debug());
        } else {
            text.push(ch);
        }
    }
    text
}

#[derive(clap::Args, Clone)]
pub(crate) struct VersionsCommand {
    /// Relative path to the project directory
    #[arg(long)]
    project: Option<PathBuf>,
}

impl Runnable for VersionsCommand {
    fn runner(&self, writer: &Writer) -> impl Runner {
        VersionsRunner {
            command: self.clone(),
            writer,
        }
    }
}

struct VersionsRunner<'a> {
    command: VersionsCommand,
    writer: &'a Writer,
}

impl Runner for VersionsRunner<'_> {
    /// Prints out the list of all available versions for the project
    async fn run(&mut self) -> Result<(), Error> {
        let client = self.api_client().await?;

        self.writer.text(&format!(
            "{} versions...\n\n",
            console::style("Fetching").bold()
        ))?;

        let project = self.project(&self.command.project).await?;

        let mut versions = client
            .versions(stack::versions::Request {
                name: project.name,
                org: project.org,
                cursor: None,
            })
            .await
            .inspect_err(|e| log::error!("Failed to fetch versions: {e:?}"))
            .wrap_err("Failed to fetch project versions. Try again later.")
            .map_err(|e| self.error(None, None, Some(e.into())))?;

        if versions.is_empty() {
            self.writer
                .text(&format!("{}", "No versions found".yellow()))?;

            self.writer.json(json!({"success": true, "versions": []}))?;
            return Ok(());
        }

        // Show the latest version at the bottom
        versions.reverse();

        for v in &versions {
            let updated_at = v.updated_at.format("%Y-%m-%d %H:%M:%S").to_string();

            let message = display_message(v.message.as_deref());

            self.writer.text(&format!(
                "{} {}\n{}\n\n",
                v.version,
                updated_at.dimmed(),
                message
            ))?;
        }

        self.writer
            .json(json!({"success": true, "versions": versions}))?;

        Ok(())
    }
}
