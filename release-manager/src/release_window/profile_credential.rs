use super::DockerHubProfile;

/// What a profile asks for and stores during the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileCredential<'a> {
    /// One secret value, typed without echo.
    Secret(&'a str),
    /// A Docker Hub user and access token; the token is switched off after.
    DockerHub(&'a DockerHubProfile),
}
