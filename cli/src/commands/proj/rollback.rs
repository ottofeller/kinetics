use crate::error::Error;
use crate::runner::{Runnable, Runner};
use crate::writer::Writer;
use kinetics_api::stack;
use serde_json::json;
use std::path::PathBuf;

#[derive(clap::Args, Clone)]
pub(crate) struct RollbackCommand {
    /// Specific version to rollback to (optional)
    #[arg(short, long)]
    version: Option<u32>,

    /// Relative path to the project directory
    #[arg(long)]
    project: Option<PathBuf>,
}

impl Runnable for RollbackCommand {
    fn runner(&self, writer: &Writer) -> impl Runner {
        RollbackRunner {
            command: self.clone(),
            writer,
        }
    }
}

struct RollbackRunner<'a> {
    command: RollbackCommand,
    writer: &'a Writer,
}

impl Runner for RollbackRunner<'_> {
    /// Rollback a project by one version or to a specific version
    ///
    /// Consequent rollbacks are possible and will revert one version at a time
    /// If version is specified, rollback to that specific version
    async fn run(&mut self) -> Result<(), Error> {
        let project = self.project(&self.command.project).await?;
        let client = self.api_client().await?;

        self.writer.text(&format!(
            "{} {}...\n\n",
            console::style("Rolling back").bold().green(),
            match self.command.version {
                Some(version) => format!("to version {version}"),
                None => "to the previous version".to_owned(),
            },
        ))?;

        client
            .rollback(stack::rollback::Request {
                name: project.name,
                org: project.org,
                version: self.command.version,
            })
            .await?;

        self.writer
            .text(&format!("{}\n", console::style("Done").bold()))?;

        self.writer.json(json!({"success": true}))?;
        Ok(())
    }
}
