use crate::commands::build::BuildCommand;
use crate::commands::build::pipeline::Pipeline;
use crate::error::Error;
use crate::runner::Runner;
use crate::writer::Writer;
use serde_json::json;

pub(crate) struct BuildRunner<'a> {
    pub(crate) command: BuildCommand,
    pub(crate) writer: &'a Writer,
}

impl Runner for BuildRunner<'_> {
    /// Build one or more functions
    async fn run(&mut self) -> Result<(), Error> {
        let project = self.project(&self.command.project).await?;

        Pipeline {
            project,
            writer: self.writer,
            package: self.command.package.as_deref(),
            deploy_concurrency: None,
            is_hotswap: false,
            version_message: None,
        }
        .run(&self.command.functions)
        .await?;

        self.writer.json(json!({"success": true}))?;
        Ok(())
    }
}
