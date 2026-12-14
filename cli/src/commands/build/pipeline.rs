use super::progress::{PipelineProgress, ProgressStatus};
use crate::api::client::Client;
use crate::build;
use crate::config::deploy::DeployConfig;
use crate::error::Error;
use crate::function::Function;
use crate::project::Project;
use crate::writer::Writer;
use eyre::{OptionExt, Report};
use futures::future;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;

pub struct Pipeline<'a> {
    is_deploy_enabled: bool,
    is_hotswap: bool,
    project: Project,
    package: Option<String>,
    max_concurrent: usize,
    deploy_config: Option<Arc<dyn DeployConfig>>,
    writer: &'a Writer,
    version_message: Option<String>,
}

fn is_partial_deploy(functions: &[String], package: Option<&str>) -> bool {
    !functions.is_empty() || package.is_some()
}

impl<'a> Pipeline<'a> {
    pub fn builder(writer: &'a Writer) -> PipelineBuilder<'a> {
        PipelineBuilder {
            writer,
            ..Default::default()
        }
    }

    pub async fn run(
        self,

        // Only selected functions are built and uploaded
        deploy_functions: &[String],
    ) -> Result<(), Error> {
        let client = if self.is_deploy_enabled {
            Some(Client::new(self.deploy_config.is_some()).await?)
        } else {
            None
        };

        if self.deploy_config.is_some() {
            self.writer.text(&format!(
                "    {} `{}` {}",
                console::style("Using a custom deployment configuration for").yellow(),
                console::style(&self.project.name).green().bold(),
                console::style("project").yellow(),
            ))?;
        }

        let start_time = Instant::now();

        self.writer.text(&format!(
            "{}...",
            console::style("Preparing").green().bold()
        ))?;

        let is_partial = is_partial_deploy(deploy_functions, self.package.as_deref());

        // All functions to add to the template
        let mut all_functions = build::generate_workspace(
            &self.project,
            deploy_functions,
            self.package.as_deref(),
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

        let pipeline_progress = PipelineProgress::new(
            deploy_functions.len() as u64 * if self.is_deploy_enabled { 1 } else { 0 },
            self.is_deploy_enabled,
            self.writer.is_structured(),
        );

        let deploying_progress = pipeline_progress.new_progress(&self.project.name);

        pipeline_progress
            .new_progress(&self.project.name)
            .log_stage("Building");

        build::compile_and_bundle(&deploy_functions, &pipeline_progress.total_progress_bar).await?;
        pipeline_progress.increase_current_function_position();

        let Some(client) = client else {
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

        // Define maximum number of parallel bundling jobs
        let semaphore = Arc::new(Semaphore::new(self.max_concurrent));

        let deploy_functions_len = deploy_functions.len();

        let handles = deploy_functions.into_iter().map(|mut function| {
            let client = client.clone();
            let sem = Arc::clone(&semaphore);
            let deploy_config_clone = self.deploy_config.clone();
            let pipeline_progress = pipeline_progress.clone();

            tokio::spawn(async move {
                // Acquire permit before sending request.
                let _permit = sem.acquire().await?;

                let function_progress = pipeline_progress.new_progress(&function.name);
                function_progress.log_stage("Uploading");

                match function
                    .upload(&client, deploy_config_clone.as_deref())
                    .await
                {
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

        // Check if there's an ongoing deployment and wait for it to finish
        let mut status = self.project.status().await?;
        log::debug!("Pipeline status: {:?}", status.status);
        deploying_progress.log_stage("Provisioning");

        match status.status.as_str() {
            "IN_PROGRESS" => {
                pipeline_progress
                    .total_progress_bar
                    .set_message("Waiting for previous deployment to finish...");

                while status.status == "IN_PROGRESS" {
                    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
                    status = self.project.status().await?;
                }
            }
            "FROZEN" => {
                log::info!("Project in FROZEN state. Destroy it before deploying.");
                self.project.destroy().await?;
            }
            _ => {}
        }

        pipeline_progress
            .total_progress_bar
            .set_message(if deploy_functions_len >= 5 {
                "May take longer than a minute..."
            } else {
                "Provisioning resources..."
            });

        match self
            .project
            .deploy(
                &all_functions,
                self.is_hotswap,
                is_partial,
                self.deploy_config.as_deref(),
                self.version_message,
            )
            .await
        {
            Ok(updated) if !updated => {
                deploying_progress.finish(
                    "Provisioning",
                    ProgressStatus::Warn,
                    Some("Nothing to update"),
                );
            }
            Ok(_) => {
                // Wait for stack deployment if it is updated.
                deploying_progress.progress_bar.finish_and_clear();
                let mut status = self.project.status().await?;

                // Poll the status of the deployment
                while status.status == "IN_PROGRESS" {
                    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
                    status = self.project.status().await?;
                }

                if status.status != "COMPLETE" {
                    deploying_progress.error("Provisioning");
                    pipeline_progress.total_progress_bar.finish_and_clear();

                    if status.status == "FROZEN" {
                        log::info!("Project deploy failed with FROZEN status - destroy it.");
                        if let Err(error) = self.project.destroy().await {
                            log::warn!(
                                "Failed to destroy project after deployment failure: {error:?}"
                            );
                        }
                    }

                    return Err(Error::stack_operation(&status, "Deployment failed"));
                }
            }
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

#[derive(Default)]
pub struct PipelineBuilder<'a> {
    is_deploy_enabled: Option<bool>,
    is_hotswap: Option<bool>,
    project: Option<Project>,
    package: Option<String>,
    max_concurrent: Option<usize>,
    deploy_config: Option<Arc<dyn DeployConfig>>,
    writer: &'a Writer,
    version_message: Option<String>,
}

impl<'a> PipelineBuilder<'a> {
    pub fn build(self) -> eyre::Result<Pipeline<'a>> {
        Ok(Pipeline {
            project: self
                .project
                .ok_or_eyre("No project provided to the pipeline")?,
            package: self.package,
            is_deploy_enabled: self.is_deploy_enabled.unwrap_or(false),
            is_hotswap: self.is_hotswap.unwrap_or(false),
            max_concurrent: self.max_concurrent.unwrap_or(10),
            deploy_config: self.deploy_config,
            writer: self.writer,
            version_message: self.version_message,
        })
    }

    pub fn with_deploy_enabled(mut self, is_deploy_enabled: bool) -> Self {
        self.is_deploy_enabled = Some(is_deploy_enabled);
        self
    }

    pub fn with_hotswap(mut self, is_hotswap: bool) -> Self {
        self.is_hotswap = Some(is_hotswap);
        self
    }

    pub fn set_project(mut self, project: Project) -> Self {
        self.project = Some(project);
        self
    }

    pub fn with_package(mut self, package: Option<String>) -> Self {
        self.package = package;
        self
    }

    pub fn set_max_concurrent(mut self, max_concurrent: usize) -> Self {
        self.max_concurrent = Some(max_concurrent);
        self
    }

    pub fn with_version_message(mut self, message: Option<String>) -> Self {
        self.version_message = message;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_filter_makes_a_deploy_partial() {
        assert!(!is_partial_deploy(&[], None));
        assert!(is_partial_deploy(&["Run".into()], None));
        assert!(is_partial_deploy(&[], Some("payments")));
    }
}
