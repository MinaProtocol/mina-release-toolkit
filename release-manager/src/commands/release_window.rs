use std::io::BufRead;
use std::time::Duration;

use colored::*;

use crate::cli::ReleaseWindowArgs;
use crate::docker_hub::{DockerHubClient, DockerHubError, TokenRevocation};
use crate::errors::ManagerResult;
use crate::github::{GithubClient, WorkflowInput};
use crate::release_window::{
    Interrupt, PollSettings, ProfileCredential, ProfileFile, Prompter, ReleaseProfile,
    ReleaseWindow, ReleaseWindowError, SecretValue, WindowSecret, PROFILE_PATH,
};
use crate::utils::print_operation_info;

pub async fn execute(args: ReleaseWindowArgs) -> ManagerResult<()> {
    let client = GithubClient::from_env(&args.api_url)?;
    let file = load_profiles(&client, &args).await?;
    let profile = file.profile(&args.profile)?;
    let credential = profile.credential(&args.profile)?;
    print_parameters(&args, profile, credential);

    let mut prompter = Prompter::stdin();
    let inputs = profile.resolve_inputs(&args.inputs, |prompt| prompter.line(prompt))?;
    println!(" ▶️  Workflow inputs: {}", or_dash(join_inputs(&inputs)));
    let (secrets, revocation) = read_credential(&mut prompter, credential, &args).await?;

    let window = ReleaseWindow {
        client,
        poll: poll_settings(&args),
        repo: args.repo,
        environment: profile.environment.clone(),
        workflow: profile.workflow.clone(),
        git_ref: profile.git_ref.clone(),
        inputs,
    };
    let mut interrupt = Interrupt::on_ctrl_c();
    let released = window.run(&secrets, &mut interrupt).await;
    let revoked = match &revocation {
        Some(revocation) => Some(revocation.revoke(token(&secrets, credential)).await),
        None => None,
    };
    drop(secrets);

    report_credential(profile, credential, revocation.as_ref(), &revoked);
    released?;
    revoked.transpose()?;
    Ok(())
}

/// The profiles from `--profile-file`, or else from the repository's
/// default branch.
async fn load_profiles(
    client: &GithubClient,
    args: &ReleaseWindowArgs,
) -> Result<ProfileFile, ReleaseWindowError> {
    let text = match &args.profile_file {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|source| ReleaseWindowError::ProfileRead {
                path: path.display().to_string(),
                source,
            })?
        }
        None => client
            .file_text(&args.repo, PROFILE_PATH)
            .await?
            .ok_or_else(|| ReleaseWindowError::ProfileMissing {
                repo: args.repo.to_string(),
                path: PROFILE_PATH.to_string(),
            })?,
    };
    ProfileFile::parse(&text)
}

/// Asks for the credential and returns the secrets to store. For Docker
/// Hub, also finds the token to switch off afterwards, before anything is
/// stored, so a wrong user, token or label stops here.
async fn read_credential<R: BufRead>(
    prompter: &mut Prompter<R>,
    credential: ProfileCredential<'_>,
    args: &ReleaseWindowArgs,
) -> ManagerResult<(Vec<WindowSecret>, Option<TokenRevocation>)> {
    match credential {
        ProfileCredential::Secret(name) => {
            let value = prompter.hidden(&format!(" 🔐  Value of {name}: "))?;
            Ok((vec![window_secret(name, value)], None))
        }
        ProfileCredential::DockerHub(docker_hub) => {
            let user = prompter.line(" 🐳  Docker Hub user: ")?;
            let user = SecretValue::new(user)?;
            let token = prompter.hidden(" 🔐  Docker Hub access token: ")?;

            let client = DockerHubClient::new(&args.docker_hub_api_url)?;
            let revocation = TokenRevocation::prepare(
                client,
                user.expose(),
                &docker_hub.token_label,
                token.expose(),
            )
            .await?;
            println!(
                " 🐳  Docker Hub token {:?} found; it is switched off when the release ends",
                docker_hub.token_label
            );
            let secrets = vec![
                window_secret(&docker_hub.user_secret, user),
                window_secret(&docker_hub.token_secret, token),
            ];
            Ok((secrets, Some(revocation)))
        }
    }
}

fn window_secret(name: &str, value: SecretValue) -> WindowSecret {
    WindowSecret {
        name: name.to_string(),
        value,
    }
}

/// The value of the credential's token secret.
fn token<'a>(secrets: &'a [WindowSecret], credential: ProfileCredential<'_>) -> &'a str {
    let name = match credential {
        ProfileCredential::Secret(name) => name,
        ProfileCredential::DockerHub(docker_hub) => docker_hub.token_secret.as_str(),
    };
    secrets
        .iter()
        .find(|secret| secret.name == name)
        .map_or("", |secret| secret.value.expose())
}

fn print_parameters(
    args: &ReleaseWindowArgs,
    profile: &ReleaseProfile,
    credential: ProfileCredential<'_>,
) {
    let repo = args.repo.to_string();
    let source = match &args.profile_file {
        Some(path) => format!("{} [{}]", path.display(), args.profile),
        None => format!("{PROFILE_PATH} [{}]", args.profile),
    };
    let preset: Vec<WorkflowInput> = profile
        .inputs
        .iter()
        .map(|(key, value)| WorkflowInput {
            key: key.clone(),
            value: value.clone(),
        })
        .chain(args.inputs.iter().cloned())
        .collect();
    let preset = or_dash(join_inputs(&preset));
    let asked = or_dash(profile.ask.join(", "));
    let (secrets, token_label) = match credential {
        ProfileCredential::Secret(name) => (name.to_string(), "-".to_string()),
        ProfileCredential::DockerHub(docker_hub) => (
            format!("{}, {}", docker_hub.user_secret, docker_hub.token_secret),
            docker_hub.token_label.clone(),
        ),
    };
    print_operation_info(
        "Opening a release window",
        &[
            ("Repository", repo.as_str()),
            ("Profile", source.as_str()),
            ("Environment", profile.environment.as_str()),
            ("Workflow", profile.workflow.as_str()),
            ("Ref", profile.git_ref.as_str()),
            ("Inputs", preset.as_str()),
            ("Asked for", asked.as_str()),
            ("Secrets", secrets.as_str()),
            ("Docker Hub token to switch off", token_label.as_str()),
        ],
    );
}

fn join_inputs(inputs: &[WorkflowInput]) -> String {
    inputs
        .iter()
        .map(|input| format!("{}={}", input.key, input.value))
        .collect::<Vec<_>>()
        .join(", ")
}

fn or_dash(text: String) -> String {
    if text.is_empty() {
        "-".to_string()
    } else {
        text
    }
}

/// Says what became of the credential: switched off, or still valid and to
/// be revoked by hand.
fn report_credential(
    profile: &ReleaseProfile,
    credential: ProfileCredential<'_>,
    revocation: Option<&TokenRevocation>,
    revoked: &Option<Result<(), DockerHubError>>,
) {
    let secret_name = match credential {
        ProfileCredential::Secret(name) => name,
        ProfileCredential::DockerHub(docker_hub) => docker_hub.token_secret.as_str(),
    };
    let revoke_url = profile.revoke_url.as_deref();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_window::DockerHubProfile;

    #[test]
    fn the_token_is_revoked_not_the_user() {
        let docker_hub = DockerHubProfile {
            user_secret: "DOCKER_HUB_USER".to_string(),
            token_secret: "DOCKER_HUB_PASSWORD".to_string(),
            token_label: "lightnet-release".to_string(),
        };
        let value = |text: &str| SecretValue::new(text.to_string()).unwrap();
        let secrets = vec![
            window_secret("DOCKER_HUB_PASSWORD", value("dckr_pat_x")),
            window_secret("DOCKER_HUB_USER", value("release-bot")),
        ];
        assert_eq!(
            token(&secrets, ProfileCredential::DockerHub(&docker_hub)),
            "dckr_pat_x"
        );
        assert_eq!(
            token(&secrets, ProfileCredential::Secret("DOCKER_HUB_USER")),
            "release-bot"
        );
    }
}
