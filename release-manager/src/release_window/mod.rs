//! A release window: a short-lived credential that exists in a GitHub
//! environment only while one release workflow runs.
//!
//! The credential (for example a Docker Hub user and access token) is typed
//! in when the release starts, stored as environment secrets, checked to be
//! there, and deleted again when the run ends, also when it fails, times out
//! or is interrupted with Ctrl-C. Outside the run, GitHub never holds it.
//!
//! Which environment, workflow, branch and secrets a release uses comes from
//! the repository's own `.github/release-window.toml`.

mod docker_hub_profile;
mod error;
mod interrupt;
mod poll_settings;
mod profile_credential;
mod profile_file;
mod prompter;
mod release_profile;
mod secret_value;
mod window;
mod window_secret;

pub use docker_hub_profile::DockerHubProfile;
pub use error::ReleaseWindowError;
pub use interrupt::Interrupt;
pub use poll_settings::PollSettings;
pub use profile_credential::ProfileCredential;
pub use profile_file::{ProfileFile, DEFAULT_PROFILE, PROFILE_PATH};
pub use prompter::Prompter;
pub use release_profile::ReleaseProfile;
pub use secret_value::SecretValue;
pub use window::ReleaseWindow;
pub use window_secret::WindowSecret;
