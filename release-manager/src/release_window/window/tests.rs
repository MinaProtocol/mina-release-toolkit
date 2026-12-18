//! The whole window against a mock GitHub API: whatever happens to the run,
//! the secret ends up deleted and checked gone.

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use crypto_box::aead::OsRng;
use crypto_box::SecretKey;
use serde_json::{json, Value};
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const SECRET: &str =
    "/repos/o1-labs/lightnet/environments/dockerhub-release/secrets/DOCKER_HUB_PASSWORD";
const PUBLIC_KEY: &str =
    "/repos/o1-labs/lightnet/environments/dockerhub-release/secrets/public-key";
const RUNS: &str = "/repos/o1-labs/lightnet/actions/workflows/build-release.yml/runs";
const DISPATCH: &str = "/repos/o1-labs/lightnet/actions/workflows/build-release.yml/dispatches";
const RUN: &str = "/repos/o1-labs/lightnet/actions/runs/42";
const CANCEL: &str = "/repos/o1-labs/lightnet/actions/runs/42/cancel";
const TOKEN: &str = "dckr_pat_test";

fn window(server: &MockServer) -> ReleaseWindow {
    ReleaseWindow {
        client: GithubClient::new(&server.uri(), "gh-test-token").unwrap(),
        repo: "o1-labs/lightnet".parse().unwrap(),
        environment: "dockerhub-release".to_string(),
        secret_name: "DOCKER_HUB_PASSWORD".to_string(),
        workflow: "build-release.yml".to_string(),
        git_ref: "develop".to_string(),
        inputs: vec!["mina_version=4.0.5".parse().unwrap()],
        poll: PollSettings {
            interval: Duration::from_millis(10),
            appear_timeout: Duration::from_millis(500),
            run_timeout: Duration::from_millis(500),
        },
    }
}

fn metadata(updated_at: &str) -> Value {
    json!({
        "name": "DOCKER_HUB_PASSWORD",
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": updated_at,
    })
}

fn run(status: &str, conclusion: Option<&str>) -> Value {
    json!({
        "id": 42,
        "status": status,
        "conclusion": conclusion,
        "html_url": "https://github.com/o1-labs/lightnet/actions/runs/42",
    })
}

fn runs(list: Vec<Value>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "workflow_runs": list }))
}

/// Answers the secret reads in order: one per given status (404 = absent),
/// then absent for good.
async fn secret_reads(server: &MockServer, reads: &[Option<&str>]) {
    for read in reads {
        let response = match read {
            Some(updated_at) => ResponseTemplate::new(200).set_body_json(metadata(updated_at)),
            None => ResponseTemplate::new(404),
        };
        Mock::given(method("GET"))
            .and(path(SECRET))
            .respond_with(response)
            .up_to_n_times(1)
            .mount(server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path(SECRET))
        .respond_with(ResponseTemplate::new(404))
        .mount(server)
        .await;
}

/// Serves the environment key and accepts the write; returns the private key
/// so a test can open what was sent.
async fn accepts_secret(server: &MockServer) -> SecretKey {
    let key = SecretKey::generate(&mut OsRng);
    Mock::given(method("GET"))
        .and(path(PUBLIC_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "key_id": "568250167242549743",
            "key": BASE64.encode(key.public_key().as_bytes()),
        })))
        .mount(server)
        .await;
    Mock::given(method("PUT"))
        .and(path(SECRET))
        .respond_with(ResponseTemplate::new(201))
        .expect(1)
        .mount(server)
        .await;
    key
}

async fn deletes_secret(server: &MockServer, times: u64) {
    Mock::given(method("DELETE"))
        .and(path(SECRET))
        .respond_with(ResponseTemplate::new(204))
        .expect(times)
        .mount(server)
        .await;
}

/// The run list is empty before the dispatch and holds run 42 after it.
async fn dispatch_starts_run(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path(RUNS))
        .respond_with(runs(vec![]))
        .up_to_n_times(1)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(RUNS))
        .and(query_param("event", "workflow_dispatch"))
        .and(query_param("branch", "develop"))
        .respond_with(runs(vec![run("queued", None)]))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path(DISPATCH))
        .and(body_json(json!({
            "ref": "develop",
            "inputs": { "mina_version": "4.0.5" },
        })))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(server)
        .await;
}

/// The run is in progress once, then ends as `run_end`.
async fn run_ends(server: &MockServer, run_end: Value) {
    Mock::given(method("GET"))
        .and(path(RUN))
        .respond_with(ResponseTemplate::new(200).set_body_json(run("in_progress", None)))
        .up_to_n_times(1)
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path(RUN))
        .respond_with(ResponseTemplate::new(200).set_body_json(run_end))
        .mount(server)
        .await;
}

fn value() -> SecretValue {
    SecretValue::new(TOKEN.to_string()).unwrap()
}

async fn run_window(server: &MockServer) -> Result<WorkflowRun, ReleaseWindowError> {
    let (_sender, mut interrupt) = Interrupt::manual();
    window(server).run(&value(), &mut interrupt).await
}

#[tokio::test]
async fn successful_run_stores_the_sealed_value_and_deletes_it() {
    let server = MockServer::start().await;
    secret_reads(&server, &[None, Some("2026-12-18T10:00:00Z")]).await;
    let key = accepts_secret(&server).await;
    dispatch_starts_run(&server).await;
    run_ends(&server, run("completed", Some("success"))).await;
    deletes_secret(&server, 1).await;

    let finished = run_window(&server).await.unwrap();
    assert_eq!(finished.id, 42);

    let requests = server.received_requests().await.unwrap();
    let put = requests
        .iter()
        .find(|request| request.method.as_str() == "PUT")
        .unwrap();
    let body: Value = serde_json::from_slice(&put.body).unwrap();
    assert_eq!(body["key_id"], "568250167242549743");
    let sealed = BASE64
        .decode(body["encrypted_value"].as_str().unwrap())
        .unwrap();
    assert_eq!(key.unseal(&sealed).unwrap(), TOKEN.as_bytes());
    assert!(!String::from_utf8_lossy(&put.body).contains(TOKEN));
    assert!(requests.iter().all(|request| request
        .headers
        .get("authorization")
        .is_some_and(|value| value == "Bearer gh-test-token")));

    // The secret is deleted only after the run has completed.
    let delete = requests
        .iter()
        .position(|request| request.method.as_str() == "DELETE")
        .unwrap();
    let last_run_read = requests
        .iter()
        .rposition(|request| request.url.path() == RUN)
        .unwrap();
    assert!(delete > last_run_read);
}

#[tokio::test]
async fn failed_run_is_reported_and_the_secret_still_deleted() {
    let server = MockServer::start().await;
    secret_reads(&server, &[None, Some("2026-12-18T10:00:00Z")]).await;
    accepts_secret(&server).await;
    dispatch_starts_run(&server).await;
    run_ends(&server, run("completed", Some("failure"))).await;
    deletes_secret(&server, 1).await;

    let error = run_window(&server).await.unwrap_err();
    assert!(matches!(
        error,
        ReleaseWindowError::RunFailed {
            conclusion: RunConclusion::Failure,
            ..
        }
    ));
}

#[tokio::test]
async fn unconfirmed_write_stops_before_the_dispatch() {
    let server = MockServer::start().await;
    // A leftover secret that the write did not update.
    secret_reads(
        &server,
        &[Some("2026-12-01T00:00:00Z"), Some("2026-12-01T00:00:00Z")],
    )
    .await;
    accepts_secret(&server).await;
    Mock::given(method("POST"))
        .and(path(DISPATCH))
        .respond_with(ResponseTemplate::new(204))
        .expect(0)
        .mount(&server)
        .await;
    deletes_secret(&server, 1).await;

    let error = run_window(&server).await.unwrap_err();
    assert!(matches!(error, ReleaseWindowError::SecretNotStored { .. }));
}

#[tokio::test]
async fn interrupt_cancels_the_run_and_deletes_the_secret() {
    let server = MockServer::start().await;
    secret_reads(&server, &[None, Some("2026-12-18T10:00:00Z")]).await;
    accepts_secret(&server).await;
    dispatch_starts_run(&server).await;
    Mock::given(method("GET"))
        .and(path(RUN))
        .respond_with(ResponseTemplate::new(200).set_body_json(run("in_progress", None)))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(CANCEL))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&server)
        .await;
    deletes_secret(&server, 1).await;

    let (sender, mut interrupt) = Interrupt::manual();
    let mut window = window(&server);
    window.poll.run_timeout = Duration::from_secs(30);
    let value = value();
    // Interrupt once the run is being watched, however slow the setup is.
    let interrupt_soon = async {
        while !server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .any(|request| request.url.path() == RUN)
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        sender.send(true).unwrap();
    };
    let (result, ()) = tokio::join!(window.run(&value, &mut interrupt), interrupt_soon);
    assert!(
        matches!(result, Err(ReleaseWindowError::Interrupted)),
        "{result:?}"
    );
}

#[tokio::test]
async fn run_that_never_finishes_is_cancelled_after_the_timeout() {
    let server = MockServer::start().await;
    secret_reads(&server, &[None, Some("2026-12-18T10:00:00Z")]).await;
    accepts_secret(&server).await;
    dispatch_starts_run(&server).await;
    Mock::given(method("GET"))
        .and(path(RUN))
        .respond_with(ResponseTemplate::new(200).set_body_json(run("in_progress", None)))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(CANCEL))
        .respond_with(ResponseTemplate::new(202))
        .expect(1)
        .mount(&server)
        .await;
    deletes_secret(&server, 1).await;

    let error = run_window(&server).await.unwrap_err();
    assert!(matches!(error, ReleaseWindowError::RunTimedOut { .. }));
}

#[tokio::test]
async fn run_that_never_appears_still_deletes_the_secret() {
    let server = MockServer::start().await;
    secret_reads(&server, &[None, Some("2026-12-18T10:00:00Z")]).await;
    accepts_secret(&server).await;
    Mock::given(method("GET"))
        .and(path(RUNS))
        .respond_with(runs(vec![]))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(DISPATCH))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    deletes_secret(&server, 1).await;

    let error = run_window(&server).await.unwrap_err();
    assert!(matches!(error, ReleaseWindowError::RunNotFound { .. }));
}

#[tokio::test]
async fn runs_that_existed_before_the_dispatch_are_not_taken_for_it() {
    let server = MockServer::start().await;
    secret_reads(&server, &[None, Some("2026-12-18T10:00:00Z")]).await;
    accepts_secret(&server).await;
    // Run 42 already exists; the dispatch never produces a new one.
    Mock::given(method("GET"))
        .and(path(RUNS))
        .respond_with(runs(vec![run("completed", Some("success"))]))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path(DISPATCH))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    deletes_secret(&server, 1).await;

    let error = run_window(&server).await.unwrap_err();
    assert!(matches!(error, ReleaseWindowError::RunNotFound { .. }));
}

#[tokio::test]
async fn secret_that_survives_the_delete_is_the_reported_error() {
    let server = MockServer::start().await;
    // Every read after the write still finds the secret.
    Mock::given(method("GET"))
        .and(path(SECRET))
        .respond_with(ResponseTemplate::new(404))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(SECRET))
        .respond_with(ResponseTemplate::new(200).set_body_json(metadata("2026-12-18T10:00:00Z")))
        .mount(&server)
        .await;
    accepts_secret(&server).await;
    dispatch_starts_run(&server).await;
    run_ends(&server, run("completed", Some("failure"))).await;
    Mock::given(method("DELETE"))
        .and(path(SECRET))
        .respond_with(ResponseTemplate::new(500))
        .expect(u64::from(DELETE_ATTEMPTS))
        .mount(&server)
        .await;

    let error = run_window(&server).await.unwrap_err();
    assert!(matches!(error, ReleaseWindowError::SecretLeftBehind { .. }));
}
