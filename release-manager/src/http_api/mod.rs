//! What the JSON API clients (GitHub, Docker Hub) share: turning an error
//! status into a typed failure with the service's own message.

mod api_failure;
mod error_body;

pub use api_failure::ApiFailure;
