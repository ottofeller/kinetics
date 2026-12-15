use crate::error::Error;
use crate::project::Project;
use crate::runner::{Runnable, Runner};
use crate::writer::Writer;
use crossterm::style::Stylize;
use eyre::Context;
use serde_json::json;
use std::io::{self, Write};
use std::path::PathBuf;

#[derive(clap::Args, Clone)]
pub(crate) struct DestroyCommand {
    /// Name of the project to destroy (optional, defaults to current project name)
    #[arg(short, long)]
    name: Option<String>,

    /// Relative path to the project directory
    #[arg(long)]
    project: Option<PathBuf>,
}

impl Runnable for DestroyCommand {
    fn runner(&self, writer: &Writer) -> impl Runner {
        DestroyRunner {
            command: self.clone(),
            writer,
        }
    }
}

struct DestroyRunner<'a> {
    command: DestroyCommand,
    writer: &'a Writer,
}

impl Runner for DestroyRunner<'_> {
    /// Destroys a project after user confirmation
    async fn run(&mut self) -> Result<(), Error> {
        // A failed destroy can already have removed the project from /projects.
        let mut project = self.project(&self.command.project).await?;
        if let Some(name) = &self.command.name
            && name != &project.name
        {
            project.name.clone_from(name);
            project.domain_name = None;
        }

        // Ask for confirmation (skip in structured/JSON mode)
        if !self.writer.is_structured() {
            self.writer.text(&format!(
                "You are destroying \"{}\" project.\n",
                project.name.as_str().blue()
            ))?;
            self.writer.text(&format!(
                "{} {}: ",
                "Do you want to proceed?".bold(),
                "[y/N]".dim()
            ))?;

            io::stdout()
                .flush()
                .wrap_err("Failed to process stdout")
                .map_err(|e| self.error(None, None, Some(e.into())))?;

            let mut input = String::new();

            io::stdin()
                .read_line(&mut input)
                .wrap_err("Failed to read user's input")
                .map_err(|e| self.error(None, None, Some(e.into())))?;

            if !matches!(input.trim().to_lowercase().as_ref(), "y" | "yes") {
                self.writer
                    .text(&format!("{}\n", "Destroying canceled".dim().bold()))?;
                return Ok(());
            }
        }

        self.writer
            .text(&format!("{}: {}\n", "Destroying".bold(), project.name))?;

        project.destroy().await?;
        project
            .clear_domain()
            .wrap_err("Project destroyed, but failed to update kinetics.toml")?;

        self.writer
            .text(&format!("Project {}\n", console::style("destroyed").bold()))?;

        Project::clear_cache().map_err(|e| {
            self.error(
                Some("Failed to clear project cache"),
                Some(&e.to_string()),
                Some(e.into()),
            )
        })?;

        self.writer.json(json!({"success": true}))?;
        Ok(())
    }
}
