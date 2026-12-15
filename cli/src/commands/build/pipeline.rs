use super::progress::{PipelineProgress, ProgressStatus};
use crate::api::client::Client;
use crate::build;
use crate::error::Error;
use crate::function::Function;
use crate::project::Project;
use crate::writer::Writer;
use eyre::Report;
use futures::future;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;

pub(crate) struct Pipeline<'a> {
    pub(crate) project: Project,
    pub(crate) writer: &'a Writer,
    pub(crate) package: Option<&'a str>,
    pub(crate) deploy_concurrency: Option<usize>,
    pub(crate) is_hotswap: bool,
    pub(crate) version_message: Option<String>,
}

impl Pipeline<'_> {
    pub(crate) async fn run(
        self,

        // Only selected functions are built and uploaded
        deploy_functions: &[String],
    ) -> Result<(), Error> {
        let deploy = match self.deploy_concurrency {
            Some(limit) => Some((Client::new().await?, limit)),
            None => None,
        };

        let start_time = Instant::now();

        self.writer.text(&format!(
            "{}...",
            console::style("Preparing").green().bold()
        ))?;

        let is_partial = !deploy_functions.is_empty() || self.package.is_some();

        let mut all_functions = build::generate_workspace(
            &self.project,
            deploy_functions,
            self.package,
            &self.project.build_path()?,
        )?;
        log::debug!(
            "Prepared {} Lambda functions in {:.2}s",
            all_functions.len(),
            start_time.elapsed().as_secs_f64(),
        );

        // Clear the previous line, the "Preparing..." step is not a part of the build pipeline
        self.writer.text("\r\x1B[K")?;

        let deploy_functions: Vec<Function> = all_functions
            .iter()
            .filter(|f| f.is_deploying)
            .cloned()
            .collect();

        let is_deploy = deploy.is_some();
        let uploads = if is_deploy { deploy_functions.len() } else { 0 };
        let pipeline_progress =
            PipelineProgress::new(uploads as u64, is_deploy, self.writer.is_structured());

        let deploying_progress = pipeline_progress.new_progress(&self.project.name);

        pipeline_progress
            .new_progress(&self.project.name)
            .log_stage("Building");

        build::compile_and_bundle(&deploy_functions, &pipeline_progress.total_progress_bar).await?;
        pipeline_progress.increase_current_function_position();

        let Some((client, limit)) = deploy else {
            pipeline_progress.increase_current_function_position();
            pipeline_progress.total_progress_bar.finish_and_clear();

            self.writer.text(&format!(
                "    {} `{}` project building in {:.2}s\n",
                console::style("Finished").green().bold(),
                self.project.name,
                start_time.elapsed().as_secs_f64(),
            ))?;

            return Ok(());
        };

        let semaphore = Arc::new(Semaphore::new(limit));

        let handles = deploy_functions.into_iter().map(|mut function| {
            let client = client.clone();
            let sem = Arc::clone(&semaphore);
            let pipeline_progress = pipeline_progress.clone();

            tokio::spawn(async move {
                // Acquire permit before sending request.
                let _permit = sem.acquire().await?;

                let function_progress = pipeline_progress.new_progress(&function.name);
                function_progress.log_stage("Uploading");

                match function.upload(&client).await {
                    Ok(updated) => {
                        if !updated {
                            function_progress.finish(
                                "Uploading",
                                ProgressStatus::Warn,
                                Some("No changes, skipped"),
                            );
                        }
                        Ok(())
                    }
                    Err(e) => {
                        function_progress.error("Uploading");
                        Err(e.wrap_err(format!("Failed to upload function: \"{}\"", function.name)))
                    }
                }?;

                pipeline_progress.increase_current_function_position();

                Ok(function.s3_version_id)
            })
        });

        let mut errors = Vec::new();
        let selected = all_functions.iter_mut().filter(|f| f.is_deploying);
        for (function, result) in selected.zip(future::join_all(handles).await) {
            match result.map_err(Report::msg).and_then(|result| result) {
                Ok(version) => function.s3_version_id = version,
                Err(error) => errors.push(Error::from(error)),
            }
        }

        if !errors.is_empty() {
            log::error!("Failed to process functions: {errors:?}");
            if let Some(error) = errors
                .into_iter()
                .find(|error| matches!(error, Error::Api(_)))
            {
                return Err(error);
            }

            return Err(Error::new("Failed to process function(s)", None));
        }

        deploying_progress.log_stage("Provisioning");

        pipeline_progress
            .total_progress_bar
            .set_message(if uploads >= 5 {
                "May take longer than a minute..."
            } else {
                "Provisioning resources..."
            });

        match self
            .project
            .deploy(
                &client,
                &all_functions,
                self.is_hotswap,
                is_partial,
                self.version_message,
            )
            .await
        {
            Ok(()) => deploying_progress.progress_bar.finish_and_clear(),
            Err(err) => {
                deploying_progress.error("Provisioning");
                pipeline_progress.total_progress_bar.finish_and_clear();
                return Err(err.into());
            }
        };

        pipeline_progress.increase_current_function_position();
        pipeline_progress.total_progress_bar.finish_and_clear();

        self.writer.text(&format!(
            "    {} Deployed in {:.2}s\n",
            console::style("Finished").green().bold(),
            start_time.elapsed().as_secs_f64(),
        ))?;

        Ok(())
    }
}
