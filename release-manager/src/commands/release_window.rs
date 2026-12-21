use std::time::Duration;

use colored::*;

use crate::cli::ReleaseWindowArgs;
use crate::docker_hub::{DockerHubClient, DockerHubError, TokenRevocation};
use crate::errors::ManagerResult;
use crate::github::GithubClient;
use crate::release_window::{Interrupt, PollSettings, ReleaseWindow, SecretValue};
use crate::utils::print_operation_info;

pub async fn execute(args: ReleaseWindowArgs) -> ManagerResult<()> {
    print_parameters(&args);

    let window = ReleaseWindow {
        client: GithubClient::from_env(&args.api_url)?,
        poll: poll_settings(&args),
        repo: args.repo,
        environment: args.environment,
        secret_name: args.secret,
        workflow: args.workflow,
        git_ref: args.git_ref,
        inputs: args.inputs,
    };
    let value = SecretValue::read(&format!(" 🔐  Value of {}: ", window.secret_name))?;

    let revocation = match (&args.docker_hub_user, &args.docker_hub_token_label) {
        (Some(user), Some(label)) => {
            let client = DockerHubClient::new(&args.docker_hub_api_url)?;
            let revocation = TokenRevocation::prepare(client, user, label, value.expose()).await?;
            println!(
                " 🐳  Docker Hub token {label:?} found; it is switched off when the release ends"
            );
            Some(revocation)
        }
        _ => None,
    };

    let mut interrupt = Interrupt::on_ctrl_c();
    let released = window.run(&value, &mut interrupt).await;
    let revoked = match &revocation {
        Some(revocation) => Some(revocation.revoke(value.expose()).await),
        None => None,
    };
    drop(value);

    report_credential(
        &window.secret_name,
        args.revoke_url.as_deref(),
        revocation.as_ref(),
        &revoked,
    );
    released?;
    revoked.transpose()?;
    Ok(())
}

fn print_parameters(args: &ReleaseWindowArgs) {
    let repo = args.repo.to_string();
    let inputs: Vec<String> = args
        .inputs
        .iter()
        .map(|input| format!("{}={}", input.key, input.value))
        .collect();
    let inputs = inputs.join(", ");
    let token_label = args.docker_hub_token_label.as_deref().unwrap_or("-");
    print_operation_info(
        "Opening a release window",
        &[
            ("Repository", repo.as_str()),
            ("Environment", args.environment.as_str()),
            ("Secret", args.secret.as_str()),
            ("Workflow", args.workflow.as_str()),
            ("Ref", args.git_ref.as_str()),
            ("Inputs", inputs.as_str()),
            ("Docker Hub token to switch off", token_label),
        ],
    );
}

/// Says what became of the credential: switched off, or still valid and to
/// be revoked by hand.
fn report_credential(
    secret_name: &str,
    revoke_url: Option<&str>,
    revocation: Option<&TokenRevocation>,
    revoked: &Option<Result<(), DockerHubError>>,
) {
    match (revocation, revoked) {
        (Some(revocation), Some(Ok(()))) => println!(
            "{}",
            format!(
                " 🔒  Docker Hub token {:?} is switched off; delete it in Docker Hub when you no longer need its record",
                revocation.label()
            )
            .green()
        ),
        (_, Some(Err(error))) => {
            eprintln!(
                "{}",
                format!(" ❌  Switching off the Docker Hub token failed: {error}").red()
            );
            print_revoke_reminder(secret_name, revoke_url);
        }
        _ => print_revoke_reminder(secret_name, revoke_url),
    }
}

fn print_revoke_reminder(secret_name: &str, revoke_url: Option<&str>) {
    let place = revoke_url
        .map(|url| format!(" at {url}"))
        .unwrap_or_default();
    println!(
        "{}",
        format!(
            " 🔁  GitHub no longer holds {secret_name}, but the credential itself is still valid: revoke it now{place}"
        )
        .yellow()
    );
}

fn poll_settings(args: &ReleaseWindowArgs) -> PollSettings {
    PollSettings {
        interval: Duration::from_secs(args.poll_seconds),
        appear_timeout: Duration::from_secs(args.appear_timeout_seconds),
        run_timeout: Duration::from_secs(args.run_timeout_minutes * 60),
    }
}
