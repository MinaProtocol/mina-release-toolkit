use std::time::Duration;

use colored::*;

use crate::cli::ReleaseWindowArgs;
use crate::errors::ManagerResult;
use crate::github::GithubClient;
use crate::release_window::{Interrupt, PollSettings, ReleaseWindow, SecretValue};
use crate::utils::print_operation_info;

pub async fn execute(args: ReleaseWindowArgs) -> ManagerResult<()> {
    let repo = args.repo.to_string();
    let inputs: Vec<String> = args
        .inputs
        .iter()
        .map(|input| format!("{}={}", input.key, input.value))
        .collect();
    let inputs = inputs.join(", ");
    print_operation_info(
        "Opening a release window",
        &[
            ("Repository", repo.as_str()),
            ("Environment", args.environment.as_str()),
            ("Secret", args.secret.as_str()),
            ("Workflow", args.workflow.as_str()),
            ("Ref", args.git_ref.as_str()),
            ("Inputs", inputs.as_str()),
        ],
    );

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

    let mut interrupt = Interrupt::on_ctrl_c();
    let result = window.run(value, &mut interrupt).await;

    println!(
        "{}",
        format!(
            " 🔁  GitHub no longer holds {}, but the credential itself is still valid: revoke it now{}",
            window.secret_name,
            args.revoke_url
                .map(|url| format!(" at {url}"))
                .unwrap_or_default()
        )
        .yellow()
    );
    result?;
    Ok(())
}

fn poll_settings(args: &ReleaseWindowArgs) -> PollSettings {
    PollSettings {
        interval: Duration::from_secs(args.poll_seconds),
        appear_timeout: Duration::from_secs(args.appear_timeout_seconds),
        run_timeout: Duration::from_secs(args.run_timeout_minutes * 60),
    }
}
