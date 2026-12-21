use std::collections::HashSet;
use std::future::Future;

use crate::github::{
    EnvironmentPublicKey, GithubClient, Repository, RunConclusion, WorkflowDispatch, WorkflowInput,
    WorkflowRun,
};

use super::{Interrupt, PollSettings, ReleaseWindowError, WindowSecret};

/// How often closing tries to delete the secret before giving up.
const DELETE_ATTEMPTS: u32 = 3;

/// One release run with its credential, from storing the secrets to deleting
/// them.
pub struct ReleaseWindow {
    pub client: GithubClient,
    pub repo: Repository,
    /// GitHub environment that holds the secrets.
    pub environment: String,
    /// Workflow file name (for example `build-release.yml`) or id.
    pub workflow: String,
    /// Branch or tag the run starts from.
    pub git_ref: String,
    pub inputs: Vec<WorkflowInput>,
    pub poll: PollSettings,
}

impl ReleaseWindow {
    /// Stores `secrets`, runs the workflow, and deletes every one of them
    /// again whatever happened. Returns the successful run.
    ///
    /// When a secret cannot be confirmed deleted, that error wins over any
    /// release error, because it needs action now.
    pub async fn run(
        &self,
        secrets: &[WindowSecret],
        interrupt: &mut Interrupt,
    ) -> Result<WorkflowRun, ReleaseWindowError> {
        let release = self.release(secrets, interrupt).await;
        if let Err(close_error) = self.close(secrets).await {
            if let Err(release_error) = &release {
                eprintln!(" ❌  The release failed as well: {release_error}");
            }
            return Err(close_error);
        }
        release
    }

    async fn release(
        &self,
        secrets: &[WindowSecret],
        interrupt: &mut Interrupt,
    ) -> Result<WorkflowRun, ReleaseWindowError> {
        until_interrupted(interrupt, self.open(secrets)).await?;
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

    /// Stores every secret and checks that GitHub has each new value.
    async fn open(&self, secrets: &[WindowSecret]) -> Result<(), ReleaseWindowError> {
        let key = self
            .client
            .environment_public_key(&self.repo, &self.environment)
            .await?;
        for secret in secrets {
            self.store(&key, secret).await?;
        }
        Ok(())
    }

    async fn store(
        &self,
        key: &EnvironmentPublicKey,
        secret: &WindowSecret,
    ) -> Result<(), ReleaseWindowError> {
        let before = self
            .client
            .environment_secret(&self.repo, &self.environment, &secret.name)
            .await?;
        if before.is_some() {
            println!(
                " ⚠️  {} already exists in environment {}: replacing it; it is deleted at the end",
                secret.name, self.environment
            );
        }
        let sealed = key.seal(secret.value.expose().as_bytes())?;
        self.client
            .put_environment_secret(&self.repo, &self.environment, &secret.name, &sealed)
            .await?;

        let after = self
            .client
            .environment_secret(&self.repo, &self.environment, &secret.name)
            .await?;
        match after {
            Some(after) if after.is_newer_than(before.as_ref()) => {
                println!(
                    " 🔑  {} is set in environment {} (updated {})",
                    secret.name, self.environment, after.updated_at
                );
                Ok(())
            }
            _ => Err(ReleaseWindowError::SecretNotStored {
                name: secret.name.clone(),
                environment: self.environment.clone(),
            }),
        }
    }

    /// Deletes every secret, also those that were never stored, and checks
    /// that all are gone.
    async fn close(&self, secrets: &[WindowSecret]) -> Result<(), ReleaseWindowError> {
        let mut left = Vec::new();
        for secret in secrets {
            if !self.delete(&secret.name).await {
                left.push(secret.name.as_str());
            }
        }
        if left.is_empty() {
            return Ok(());
        }
        Err(ReleaseWindowError::SecretLeftBehind {
            names: left.join(", "),
            environment: self.environment.clone(),
        })
    }

    /// Deletes one secret; true once it is checked gone.
    async fn delete(&self, name: &str) -> bool {
        for attempt in 1..=DELETE_ATTEMPTS {
            let deleted = self
                .client
                .delete_environment_secret(&self.repo, &self.environment, name)
                .await;
            match deleted {
                Ok(()) => break,
                Err(error) if attempt < DELETE_ATTEMPTS => {
                    eprintln!(" ⚠️  Deleting {name} failed ({error}); trying again");
                    tokio::time::sleep(self.poll.interval).await;
                }
                Err(error) => eprintln!(" ❌  Deleting {name} failed: {error}"),
            }
        }

        let left = self
            .client
            .environment_secret(&self.repo, &self.environment, name)
            .await;
        match left {
            Ok(None) => {
                println!(
                    " 🧹  {name} is deleted from environment {}",
                    self.environment
                );
                true
            }
            _ => false,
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
