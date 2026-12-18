use std::collections::HashSet;
use std::future::Future;

use crate::github::{
    GithubClient, Repository, RunConclusion, WorkflowDispatch, WorkflowInput, WorkflowRun,
};

use super::{Interrupt, PollSettings, ReleaseWindowError, SecretValue};

/// How often closing tries to delete the secret before giving up.
const DELETE_ATTEMPTS: u32 = 3;

/// One release run with its credential, from storing the secret to deleting
/// it.
pub struct ReleaseWindow {
    pub client: GithubClient,
    pub repo: Repository,
    /// GitHub environment that holds the secret.
    pub environment: String,
    /// Name of the secret, as the workflow reads it.
    pub secret_name: String,
    /// Workflow file name (for example `build-release.yml`) or id.
    pub workflow: String,
    /// Branch or tag the run starts from.
    pub git_ref: String,
    pub inputs: Vec<WorkflowInput>,
    pub poll: PollSettings,
}

impl ReleaseWindow {
    /// Stores `value`, runs the workflow, and deletes the secret again
    /// whatever happened. Returns the successful run.
    ///
    /// When the secret cannot be confirmed deleted, that error wins over
    /// any release error, because it needs action now.
    pub async fn run(
        &self,
        value: SecretValue,
        interrupt: &mut Interrupt,
    ) -> Result<WorkflowRun, ReleaseWindowError> {
        let release = self.release(value, interrupt).await;
        if let Err(close_error) = self.close().await {
            if let Err(release_error) = &release {
                eprintln!(" ❌  The release failed as well: {release_error}");
            }
            return Err(close_error);
        }
        release
    }

    async fn release(
        &self,
        value: SecretValue,
        interrupt: &mut Interrupt,
    ) -> Result<WorkflowRun, ReleaseWindowError> {
        until_interrupted(interrupt, self.open(value)).await?;
        let known = until_interrupted(interrupt, self.run_ids()).await?;
        until_interrupted(interrupt, self.dispatch()).await?;
        let run = until_interrupted(interrupt, self.new_run(&known)).await?;
        println!(" 🚀  Run started: {}", run.html_url);

        let finished = until_interrupted(interrupt, self.completion(&run)).await;
        let finished = match finished {
            Ok(finished) => finished,
            Err(error) => {
                self.cancel(&run).await;
                return Err(error);
            }
        };
        if !finished.succeeded() {
            return Err(ReleaseWindowError::RunFailed {
                url: finished.html_url,
                conclusion: finished.conclusion.unwrap_or(RunConclusion::Other),
            });
        }
        println!(" ✅  Run succeeded: {}", finished.html_url);
        Ok(finished)
    }

    /// Stores the secret and checks that GitHub has the new value.
    async fn open(&self, value: SecretValue) -> Result<(), ReleaseWindowError> {
        let before = self
            .client
            .environment_secret(&self.repo, &self.environment, &self.secret_name)
            .await?;
        if before.is_some() {
            println!(
                " ⚠️  {} already exists in environment {}: replacing it; it is deleted at the end",
                self.secret_name, self.environment
            );
        }
        let key = self
            .client
            .environment_public_key(&self.repo, &self.environment)
            .await?;
        let sealed = key.seal(value.expose())?;
        drop(value);
        self.client
            .put_environment_secret(&self.repo, &self.environment, &self.secret_name, &sealed)
            .await?;

        let after = self
            .client
            .environment_secret(&self.repo, &self.environment, &self.secret_name)
            .await?;
        match after {
            Some(after) if after.is_newer_than(before.as_ref()) => {
                println!(
                    " 🔑  {} is set in environment {} (updated {})",
                    self.secret_name, self.environment, after.updated_at
                );
                Ok(())
            }
            _ => Err(ReleaseWindowError::SecretNotStored {
                name: self.secret_name.clone(),
                environment: self.environment.clone(),
            }),
        }
    }

    /// Deletes the secret and checks that it is gone.
    async fn close(&self) -> Result<(), ReleaseWindowError> {
        for attempt in 1..=DELETE_ATTEMPTS {
            let deleted = self
                .client
                .delete_environment_secret(&self.repo, &self.environment, &self.secret_name)
                .await;
            match deleted {
                Ok(()) => break,
                Err(error) if attempt < DELETE_ATTEMPTS => {
                    eprintln!(" ⚠️  Deleting the secret failed ({error}); trying again");
                    tokio::time::sleep(self.poll.interval).await;
                }
                Err(error) => eprintln!(" ❌  Deleting the secret failed: {error}"),
            }
        }

        let left = self
            .client
            .environment_secret(&self.repo, &self.environment, &self.secret_name)
            .await;
        match left {
            Ok(None) => {
                println!(
                    " 🧹  {} is deleted from environment {}",
                    self.secret_name, self.environment
                );
                Ok(())
            }
            _ => Err(ReleaseWindowError::SecretLeftBehind {
                name: self.secret_name.clone(),
                environment: self.environment.clone(),
            }),
        }
    }

    /// Ids of the dispatch runs that exist before this one is started.
    async fn run_ids(&self) -> Result<HashSet<u64>, ReleaseWindowError> {
        let runs = self
            .client
            .workflow_runs(&self.repo, &self.workflow, &self.git_ref)
            .await?;
        Ok(runs.into_iter().map(|run| run.id).collect())
    }

    async fn dispatch(&self) -> Result<(), ReleaseWindowError> {
        let dispatch = WorkflowDispatch::new(&self.git_ref, &self.inputs);
        self.client
            .dispatch_workflow(&self.repo, &self.workflow, &dispatch)
            .await?;
        Ok(())
    }

    /// The newest dispatch run whose id is not in `known`.
    async fn new_run(&self, known: &HashSet<u64>) -> Result<WorkflowRun, ReleaseWindowError> {
        let search = async {
            loop {
                let runs = self
                    .client
                    .workflow_runs(&self.repo, &self.workflow, &self.git_ref)
                    .await?;
                let newest = runs
                    .into_iter()
                    .filter(|run| !known.contains(&run.id))
                    .max_by_key(|run| run.id);
                if let Some(run) = newest {
                    return Ok(run);
                }
                tokio::time::sleep(self.poll.interval).await;
            }
        };
        tokio::time::timeout(self.poll.appear_timeout, search)
            .await
            .unwrap_or_else(|_| {
                Err(ReleaseWindowError::RunNotFound {
                    workflow: self.workflow.clone(),
                    seconds: self.poll.appear_timeout.as_secs(),
                })
            })
    }

    /// Waits until `run` is completed and returns its final state.
    async fn completion(&self, run: &WorkflowRun) -> Result<WorkflowRun, ReleaseWindowError> {
        let wait = async {
            let mut last_status = None;
            loop {
                let current = self.client.workflow_run(&self.repo, run.id).await?;
                if current.is_completed() {
                    return Ok(current);
                }
                if last_status != Some(current.status) {
                    println!(" ⏳  Run is {}", current.status);
                    last_status = Some(current.status);
                }
                tokio::time::sleep(self.poll.interval).await;
            }
        };
        tokio::time::timeout(self.poll.run_timeout, wait)
            .await
            .unwrap_or_else(|_| {
                Err(ReleaseWindowError::RunTimedOut {
                    url: run.html_url.clone(),
                    minutes: self.poll.run_timeout.as_secs() / 60,
                })
            })
    }

    /// Cancels a run that is no longer waited for, so it does not go on
    /// without its secret. Best effort: a failure is reported, not returned.
    async fn cancel(&self, run: &WorkflowRun) {
        match self.client.cancel_workflow_run(&self.repo, run.id).await {
            Ok(()) => println!(" 🛑  Cancelled run {}", run.html_url),
            Err(error) => eprintln!(" ⚠️  Could not cancel run {}: {error}", run.html_url),
        }
    }
}

/// Runs `step` unless `interrupt` is triggered first.
async fn until_interrupted<T>(
    interrupt: &mut Interrupt,
    step: impl Future<Output = Result<T, ReleaseWindowError>>,
) -> Result<T, ReleaseWindowError> {
    tokio::select! {
        biased;
        _ = interrupt.received() => Err(ReleaseWindowError::Interrupted),
        result = step => result,
    }
}

#[cfg(test)]
mod tests;
