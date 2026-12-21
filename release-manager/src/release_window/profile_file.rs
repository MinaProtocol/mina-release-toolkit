use std::collections::BTreeMap;

use serde::Deserialize;

use super::{ReleaseProfile, ReleaseWindowError};

/// Where a repository keeps its release profiles.
pub const PROFILE_PATH: &str = ".github/release-window.toml";

/// The profile used when none is named.
pub const DEFAULT_PROFILE: &str = "release";

/// The release profiles of one repository, by name.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct ProfileFile {
    pub profiles: BTreeMap<String, ReleaseProfile>,
}

impl ProfileFile {
    pub fn parse(text: &str) -> Result<Self, ReleaseWindowError> {
        toml::from_str(text).map_err(|error| ReleaseWindowError::ProfileInvalid(Box::new(error)))
    }

    /// The profile called `name`.
    pub fn profile(&self, name: &str) -> Result<&ReleaseProfile, ReleaseWindowError> {
        self.profiles
            .get(name)
            .ok_or_else(|| ReleaseWindowError::ProfileNotFound {
                profile: name.to_string(),
                available: self.profiles.keys().cloned().collect::<Vec<_>>().join(", "),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_window::ProfileCredential;

    const LIGHTNET: &str = r#"
        [release]
        environment = "dockerhub-release"
        workflow = "build-release.yml"
        ref = "develop"
        ask = ["mina_version", "mina_deb_version"]

        [release.inputs]
        archs = "amd64,arm64"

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

    #[test]
    fn reads_a_docker_hub_profile() {
        let file = ProfileFile::parse(LIGHTNET).unwrap();
        let release = file.profile(DEFAULT_PROFILE).unwrap();
        assert_eq!(release.environment, "dockerhub-release");
        assert_eq!(release.workflow, "build-release.yml");
        assert_eq!(release.git_ref, "develop");
        assert_eq!(release.ask, ["mina_version", "mina_deb_version"]);
        assert_eq!(release.inputs["archs"], "amd64,arm64");
        let ProfileCredential::DockerHub(docker_hub) = release.credential("release").unwrap()
        else {
            panic!("expected a Docker Hub credential");
        };
        assert_eq!(docker_hub.user_secret, "DOCKER_HUB_USER");
        assert_eq!(docker_hub.token_secret, "DOCKER_HUB_PASSWORD");
        assert_eq!(docker_hub.token_label, "lightnet-release");
    }

    #[test]
    fn reads_a_single_secret_profile() {
        let file = ProfileFile::parse(LIGHTNET).unwrap();
        let npm = file.profile("npm").unwrap();
        assert_eq!(
            npm.credential("npm").unwrap(),
            ProfileCredential::Secret("NPM_TOKEN")
        );
        assert!(npm.inputs.is_empty() && npm.ask.is_empty());
    }

    #[test]
    fn unknown_profile_lists_the_known_ones() {
        let file = ProfileFile::parse(LIGHTNET).unwrap();
        let error = file.profile("prerelease").unwrap_err().to_string();
        assert!(error.contains("prerelease"), "{error}");
        assert!(error.contains("npm, release"), "{error}");
    }

    #[test]
    fn rejects_a_misspelt_key() {
        let text = LIGHTNET.replace("token_label", "token_lable");
        assert!(matches!(
            ProfileFile::parse(&text),
            Err(ReleaseWindowError::ProfileInvalid(_))
        ));
    }

    #[test]
    fn needs_exactly_one_credential() {
        let none =
            ProfileFile::parse("[x]\nenvironment = \"e\"\nworkflow = \"w.yml\"\nref = \"main\"\n")
                .unwrap();
        assert!(matches!(
            none.profile("x").unwrap().credential("x"),
            Err(ReleaseWindowError::ProfileCredential { .. })
        ));

        let both = LIGHTNET.replace(
            "ask = [\"mina_version\", \"mina_deb_version\"]",
            "secret = \"S\"",
        );
        let file = ProfileFile::parse(&both).unwrap();
        assert!(matches!(
            file.profile("release").unwrap().credential("release"),
            Err(ReleaseWindowError::ProfileCredential { .. })
        ));
    }
}
