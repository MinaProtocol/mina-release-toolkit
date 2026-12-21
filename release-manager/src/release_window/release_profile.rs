use std::collections::BTreeMap;

use serde::Deserialize;

use crate::github::WorkflowInput;

use super::{DockerHubProfile, ProfileCredential, ReleaseWindowError};

/// How one kind of release of a repository runs: one table of
/// `.github/release-window.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseProfile {
    /// GitHub environment that holds the credential during the run.
    pub environment: String,
    /// Workflow file name (for example `build-release.yml`) or id.
    pub workflow: String,
    /// Branch or tag the run starts from.
    #[serde(rename = "ref")]
    pub git_ref: String,
    /// Workflow inputs, and the answer offered for an input in `ask`.
    #[serde(default)]
    pub inputs: BTreeMap<String, String>,
    /// Workflow inputs to ask for before the release starts.
    #[serde(default)]
    pub ask: Vec<String>,
    /// Name of a single secret to store. Either this or `docker_hub`.
    #[serde(default)]
    pub secret: Option<String>,
    /// Where to revoke a single secret by hand, printed as a reminder.
    #[serde(default)]
    pub revoke_url: Option<String>,
    /// A Docker Hub user and token to store. Either this or `secret`.
    #[serde(default)]
    pub docker_hub: Option<DockerHubProfile>,
}

impl ReleaseProfile {
    /// The credential to ask for; `name` is the profile's name, for the
    /// error when it names none or both.
    pub fn credential(&self, name: &str) -> Result<ProfileCredential<'_>, ReleaseWindowError> {
        match (&self.secret, &self.docker_hub) {
            (Some(secret), None) => Ok(ProfileCredential::Secret(secret)),
            (None, Some(docker_hub)) => Ok(ProfileCredential::DockerHub(docker_hub)),
            _ => Err(ReleaseWindowError::ProfileCredential {
                profile: name.to_string(),
            }),
        }
    }

    /// The workflow inputs of the run: the profile's, then an answer for
    /// each input in `ask`, then `given` (from the command line) over all of
    /// them. An input in `given` is not asked for. `answer` gets the prompt
    /// and returns what was typed; an empty answer takes the profile's value,
    /// and is an error when there is none.
    pub fn resolve_inputs(
        &self,
        given: &[WorkflowInput],
        mut answer: impl FnMut(&str) -> Result<String, ReleaseWindowError>,
    ) -> Result<Vec<WorkflowInput>, ReleaseWindowError> {
        let mut inputs = self.inputs.clone();
        for key in &self.ask {
            if given.iter().any(|input| &input.key == key) {
                continue;
            }
            let offered = self.inputs.get(key);
            let prompt = match offered {
                Some(value) => format!(" ✏️  {key} [{value}]: "),
                None => format!(" ✏️  {key}: "),
            };
            let typed = answer(&prompt)?;
            let value = match (typed.is_empty(), offered) {
                (false, _) => typed,
                (true, Some(value)) => value.clone(),
                (true, None) => return Err(ReleaseWindowError::InputRequired { key: key.clone() }),
            };
            inputs.insert(key.clone(), value);
        }
        for input in given {
            inputs.insert(input.key.clone(), input.value.clone());
        }
        Ok(inputs
            .into_iter()
            .map(|(key, value)| WorkflowInput { key, value })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    fn profile() -> ReleaseProfile {
        ReleaseProfile {
            environment: "dockerhub-release".to_string(),
            workflow: "build-release.yml".to_string(),
            git_ref: "develop".to_string(),
            inputs: [
                ("archs", "amd64,arm64"),
                ("mina_deb_version", "4.0.4-c9e2eac"),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
            ask: vec!["mina_version".to_string(), "mina_deb_version".to_string()],
            secret: Some("S".to_string()),
            revoke_url: None,
            docker_hub: None,
        }
    }

    /// Answers prompts in order and records them.
    fn answers<'a>(
        typed: &'a [&'a str],
        prompts: &'a mut Vec<String>,
    ) -> impl FnMut(&str) -> Result<String, ReleaseWindowError> + 'a {
        let mut typed: VecDeque<&str> = typed.iter().copied().collect();
        move |prompt| {
            prompts.push(prompt.to_string());
            Ok(typed.pop_front().expect("asked too often").to_string())
        }
    }

    fn pairs(inputs: &[WorkflowInput]) -> Vec<(&str, &str)> {
        inputs
            .iter()
            .map(|input| (input.key.as_str(), input.value.as_str()))
            .collect()
    }

    #[test]
    fn asks_for_each_input_and_keeps_the_profile_ones() {
        let mut prompts = Vec::new();
        let inputs = profile()
            .resolve_inputs(&[], answers(&["4.0.6", "4.0.6-a58f371"], &mut prompts))
            .unwrap();
        assert_eq!(
            pairs(&inputs),
            [
                ("archs", "amd64,arm64"),
                ("mina_deb_version", "4.0.6-a58f371"),
                ("mina_version", "4.0.6"),
            ]
        );
        assert_eq!(
            prompts,
            [
                " ✏️  mina_version: ",
                " ✏️  mina_deb_version [4.0.4-c9e2eac]: "
            ]
        );
    }

    #[test]
    fn an_empty_answer_takes_the_profile_value() {
        let mut prompts = Vec::new();
        let inputs = profile()
            .resolve_inputs(&[], answers(&["4.0.6", ""], &mut prompts))
            .unwrap();
        assert!(pairs(&inputs).contains(&("mina_deb_version", "4.0.4-c9e2eac")));
    }

    #[test]
    fn an_empty_answer_without_a_profile_value_is_an_error() {
        let mut prompts = Vec::new();
        let error = profile()
            .resolve_inputs(&[], answers(&[""], &mut prompts))
            .unwrap_err();
        assert!(
            matches!(&error, ReleaseWindowError::InputRequired { key } if key == "mina_version"),
            "{error:?}"
        );
    }

    #[test]
    fn command_line_inputs_win_and_are_not_asked_for() {
        let given = vec![
            "mina_version=4.0.6".parse().unwrap(),
            "archs=amd64".parse().unwrap(),
        ];
        let mut prompts = Vec::new();
        let inputs = profile()
            .resolve_inputs(&given, answers(&["4.0.6-a58f371"], &mut prompts))
            .unwrap();
        assert_eq!(
            pairs(&inputs),
            [
                ("archs", "amd64"),
                ("mina_deb_version", "4.0.6-a58f371"),
                ("mina_version", "4.0.6"),
            ]
        );
        assert_eq!(prompts, [" ✏️  mina_deb_version [4.0.4-c9e2eac]: "]);
    }
}
