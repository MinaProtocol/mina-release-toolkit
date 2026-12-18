//! Token revocation against a mock Docker Hub API.

use serde_json::{json, Value};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

const USER: &str = "o1labsci";
const SECRET: &str = "dckr_pat_test";
const LABEL: &str = "lightnet-release-2026-12-18";
const UUID: &str = "b30bbf97-506c-4ecd-aabc-842f3cb484fb";
const TOKEN_PATH: &str = "/v2/access-tokens/b30bbf97-506c-4ecd-aabc-842f3cb484fb";

fn token(uuid: &str, label: &str, is_active: bool) -> Value {
    json!({ "uuid": uuid, "token_label": label, "is_active": is_active, "token": "***" })
}

/// Logins answer in order: `true` = accepted, `false` = refused (401).
async fn logins(server: &MockServer, answers: &[bool]) {
    for accepted in answers {
        let response = if *accepted {
            ResponseTemplate::new(200).set_body_json(json!({ "access_token": "jwt-test" }))
        } else {
            ResponseTemplate::new(401).set_body_json(json!({ "detail": "incorrect credentials" }))
        };
        Mock::given(method("POST"))
            .and(path("/v2/auth/token"))
            .and(body_json(json!({ "identifier": USER, "secret": SECRET })))
            .respond_with(response)
            .up_to_n_times(1)
            .expect(1)
            .mount(server)
            .await;
    }
}

async fn token_pages(server: &MockServer, pages: Vec<Vec<Value>>) {
    let count = pages.len();
    for (index, results) in pages.into_iter().enumerate() {
        let page = index + 1;
        let next = (page < count).then(|| format!("/v2/access-tokens?page={}", page + 1));
        Mock::given(method("GET"))
            .and(path("/v2/access-tokens"))
            .and(query_param("page", page.to_string()))
            .and(header("authorization", "Bearer jwt-test"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "results": results, "next": next })),
            )
            .expect(1)
            .mount(server)
            .await;
    }
}

async fn switch(server: &MockServer, is_active: bool, times: u64) {
    Mock::given(method("PATCH"))
        .and(path(TOKEN_PATH))
        .and(header("authorization", "Bearer jwt-test"))
        .and(body_json(json!({ "is_active": is_active })))
        .respond_with(ResponseTemplate::new(200).set_body_json(token(UUID, LABEL, is_active)))
        .expect(times)
        .mount(server)
        .await;
}

async fn prepare(server: &MockServer) -> Result<TokenRevocation, DockerHubError> {
    let client = DockerHubClient::new(&server.uri()).unwrap();
    TokenRevocation::prepare(client, USER, LABEL, SECRET).await
}

/// A prepared revocation of `UUID`, without touching the server.
fn prepared(server: &MockServer) -> TokenRevocation {
    TokenRevocation {
        client: DockerHubClient::new(&server.uri()).unwrap(),
        username: USER.to_string(),
        label: LABEL.to_string(),
        uuid: UUID.to_string(),
    }
}

#[tokio::test]
async fn prepare_finds_the_one_active_token_with_the_label_across_pages() {
    let server = MockServer::start().await;
    logins(&server, &[true]).await;
    token_pages(
        &server,
        vec![
            vec![
                token("other", "ci-pull", true),
                // An old token with the same label that is already off.
                token("old", LABEL, false),
            ],
            vec![token(UUID, LABEL, true)],
        ],
    )
    .await;

    let revocation = prepare(&server).await.unwrap();
    assert_eq!(revocation.uuid, UUID);
}

#[tokio::test]
async fn prepare_fails_when_no_active_token_has_the_label() {
    let server = MockServer::start().await;
    logins(&server, &[true]).await;
    token_pages(&server, vec![vec![token(UUID, LABEL, false)]]).await;

    assert!(matches!(
        prepare(&server).await,
        Err(DockerHubError::TokenNotFound { .. })
    ));
}

#[tokio::test]
async fn prepare_fails_when_the_label_is_not_unique() {
    let server = MockServer::start().await;
    logins(&server, &[true]).await;
    token_pages(
        &server,
        vec![vec![token(UUID, LABEL, true), token("twin", LABEL, true)]],
    )
    .await;

    assert!(matches!(
        prepare(&server).await,
        Err(DockerHubError::AmbiguousLabel { count: 2, .. })
    ));
}

#[tokio::test]
async fn prepare_fails_when_the_token_does_not_log_in() {
    let server = MockServer::start().await;
    logins(&server, &[false]).await;

    let error = prepare(&server).await.err().unwrap();
    assert!(error.is_refused_credential());
    assert!(error.to_string().contains("incorrect credentials"));
}

#[tokio::test]
async fn revoke_switches_the_token_off_and_confirms_it_no_longer_logs_in() {
    let server = MockServer::start().await;
    logins(&server, &[true, false]).await;
    switch(&server, false, 1).await;
    switch(&server, true, 0).await;

    prepared(&server).revoke(SECRET).await.unwrap();
}

#[tokio::test]
async fn revoke_switches_back_on_a_token_that_was_not_the_given_one() {
    let server = MockServer::start().await;
    // The given token still logs in after the labelled one was switched off.
    logins(&server, &[true, true]).await;
    switch(&server, false, 1).await;
    switch(&server, true, 1).await;

    assert!(matches!(
        prepared(&server).revoke(SECRET).await,
        Err(DockerHubError::LabelNamesAnotherToken {
            reactivated: true,
            ..
        })
    ));
}

#[tokio::test]
async fn revoke_is_unconfirmed_when_the_check_login_fails_otherwise() {
    let server = MockServer::start().await;
    logins(&server, &[true]).await;
    Mock::given(method("POST"))
        .and(path("/v2/auth/token"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    switch(&server, false, 1).await;
    switch(&server, true, 0).await;

    assert!(matches!(
        prepared(&server).revoke(SECRET).await,
        Err(DockerHubError::Unconfirmed { .. })
    ));
}
