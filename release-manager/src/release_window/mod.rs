//! A release window: a short-lived credential that exists in a GitHub
//! environment only while one release workflow runs.
//!
//! The credential (for example a Docker Hub access token) is typed in when
//! the release starts, stored as an environment secret, checked to be there,
//! and deleted again when the run ends, also when it fails, times out or is
//! interrupted with Ctrl-C. In between, GitHub never holds it.

mod error;
mod interrupt;
mod poll_settings;
mod secret_value;
mod window;

pub use error::ReleaseWindowError;
pub use interrupt::Interrupt;
pub use poll_settings::PollSettings;
pub use secret_value::SecretValue;
pub use window::ReleaseWindow;
