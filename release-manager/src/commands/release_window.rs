use std::io::BufRead;
use std::time::Duration;

use colored::*;

use crate::cli::ReleaseWindowArgs;
use crate::docker_hub::config::ACCESS_TOKENS_PAGE;
use crate::docker_hub::DockerHubClient;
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
    let secrets = read_credential(&mut prompter, credential, &args).await?;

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
    drop(secrets);

    print_revoke_reminder(profile, credential);
    released?;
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
/// Hub, checks first that the user and token log in, so a typo stops here,
/// before anything is stored.
async fn read_credential<R: BufRead>(
    prompter: &mut Prompter<R>,
    credential: ProfileCredential<'_>,
    args: &ReleaseWindowArgs,
) -> ManagerResult<Vec<WindowSecret>> {
    match credential {
        ProfileCredential::Secret(name) => {
            let value = prompter.hidden(&format!(" 🔐  Value of {name}: "))?;
            Ok(vec![window_secret(name, value)])
        }
        ProfileCredential::DockerHub(docker_hub) => {
            let user = prompter.line(" 🐳  Docker Hub user: ")?;
            let user = SecretValue::new(user)?;
            let token = prompter.hidden(" 🔐  Docker Hub access token: ")?;

            DockerHubClient::new(&args.docker_hub_api_url)?
                .check_login(user.expose(), token.expose())
                .await?;
            println!(
                " 🐳  Docker Hub accepts user {} with this token",
                user.expose()
            );
            Ok(vec![
                window_secret(&docker_hub.user_secret, user),
                window_secret(&docker_hub.token_secret, token),
            ])
        }
    }
}

fn window_secret(name: &str, value: SecretValue) -> WindowSecret {
    WindowSecret {
        name: name.to_string(),
        value,
    }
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
            format!("{:?}", docker_hub.token_label),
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
            (
                "Docker Hub token to switch off afterwards",
                token_label.as_str(),
            ),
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

/// Reminds to revoke the credential: GitHub no longer holds it, but it
/// still works.
fn print_revoke_reminder(profile: &ReleaseProfile, credential: ProfileCredential<'_>) {
    println!("{}", revoke_reminder(profile, credential).yellow());
}

fn revoke_reminder(profile: &ReleaseProfile, credential: ProfileCredential<'_>) -> String {
    match credential {
        ProfileCredential::DockerHub(docker_hub) => format!(
            " 🔁  GitHub no longer holds the Docker Hub token, but it still works: switch off or delete {:?} now at {ACCESS_TOKENS_PAGE}",
            docker_hub.token_label
        ),
        ProfileCredential::Secret(name) => {
            let place = profile
                .revoke_url
                .as_deref()
                .map(|url| format!(" at {url}"))
                .unwrap_or_default();
            format!(
                " 🔁  GitHub no longer holds {name}, but the credential itself is still valid: revoke it now{place}"
            )
        }
    }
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
    use crate::release_window::ProfileFile;

    const PROFILES: &str = r#"
        [release]
        environment = "dockerhub-release"
        workflow = "build-release.yml"
        ref = "develop"
        [release.docker_hub]
        user_secret = "DOCKER_HUB_USER"
        token_secret = "DOCKER_HUB_PASSWORD"
        token_label = "lightnet-release"

        [npm]
        environment = "npm"
        workflow = "publish.yml"
        ref = "main"
        secret = "NPM_TOKEN"
        revoke_url = "https://www.npmjs.com/settings/tokens"
    "#;

    fn reminder(name: &str) -> String {
        let file = ProfileFile::parse(PROFILES).unwrap();
        let profile = file.profile(name).unwrap();
        revoke_reminder(profile, profile.credential(name).unwrap())
    }

    #[test]
    fn docker_hub_reminder_names_the_token_and_the_page() {
        let text = reminder("release");
        assert!(text.contains("\"lightnet-release\""), "{text}");
        assert!(text.contains(ACCESS_TOKENS_PAGE), "{text}");
    }

    #[test]
    fn single_secret_reminder_names_the_secret_and_its_url() {
        let text = reminder("npm");
        assert!(text.contains("NPM_TOKEN"), "{text}");
        assert!(
            text.contains("https://www.npmjs.com/settings/tokens"),
            "{text}"
        );
    }

    fn args(docker_hub_api_url: String) -> ReleaseWindowArgs {
        ReleaseWindowArgs {
            repo: "o1-labs/mina-lightnet-docker".parse().unwrap(),
            profile: "release".to_string(),
            profile_file: None,
            inputs: Vec::new(),
            docker_hub_api_url,
            poll_seconds: 15,
            appear_timeout_seconds: 120,
            run_timeout_minutes: 180,
            api_url: "https://api.github.invalid".to_string(),
        }
    }

    /// Reads the Docker Hub credential from piped lines against a Docker Hub
    /// that answers the login with `status`.
    async fn docker_hub_credential(status: u16) -> ManagerResult<Vec<WindowSecret>> {
        use std::io::Cursor;
        use wiremock::matchers::{body_json, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v2/auth/token"))
            .and(body_json(
                serde_json::json!({ "identifier": "release-bot", "secret": "dckr_pat_x" }),
            ))
            .respond_with(
                ResponseTemplate::new(status)
                    .set_body_json(serde_json::json!({ "access_token": "jwt" })),
            )
            .expect(1)
            .mount(&server)
            .await;
        let file = ProfileFile::parse(PROFILES).unwrap();
        let credential = file
            .profile("release")
            .unwrap()
            .credential("release")
            .unwrap();
        let mut prompter = Prompter::new(Cursor::new("release-bot\ndckr_pat_x\n"), false);
        read_credential(&mut prompter, credential, &args(server.uri())).await
    }

    #[tokio::test]
    async fn docker_hub_credential_is_checked_and_stored_under_the_profile_names() {
        let secrets = docker_hub_credential(200).await.unwrap();
        let stored: Vec<(&str, &str)> = secrets
            .iter()
            .map(|secret| (secret.name.as_str(), secret.value.expose()))
            .collect();
        assert_eq!(
            stored,
            [
                ("DOCKER_HUB_USER", "release-bot"),
                ("DOCKER_HUB_PASSWORD", "dckr_pat_x"),
            ]
        );
    }

    #[tokio::test]
    async fn a_refused_docker_hub_login_stops_before_anything_is_stored() {
        assert!(docker_hub_credential(401).await.is_err());
    }
}
