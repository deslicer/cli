// ENV_LOCK only serializes env access across single-threaded tests;
// holding it across the await is safe (no cross-task contention).
#![allow(clippy::await_holding_lock)]

use deslicer_cli::ci::CiPlatform;
use deslicer_cli::errors::CliError;
use deslicer_cli::observer_client::Client;
use deslicer_cli::oidc_exchange;
use deslicer_cli::resolver;
use deslicer_cli::token_source::TokenSource;
use deslicer_cli::Ctx;
use std::sync::Mutex;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn test_ctx(deslicer_api_url: url::Url, observer_api_url: Option<url::Url>) -> Ctx {
    Ctx {
        deslicer_api_url,
        observer_api_url,
        ci_override: None,
        log_format: deslicer_cli::cli::LogFormat::Human,
    }
}

#[tokio::test]
async fn resolve_happy_path() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cli/resolve-backend"))
        .and(header("Authorization", "Bearer test-jwt"))
        .and(header("X-Deslicer-CI-Platform", "github"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "observer_api_url": "https://observer.example.test/",
            "audience": "https://api.deslicer.ai",
            "resolution_path": "installation_binding"
        })))
        .mount(&server)
        .await;

    let ctx = test_ctx(url::Url::parse(&server.uri()).unwrap(), None);
    let backend = resolver::resolve(&ctx, "test-jwt", CiPlatform::Github, Some("staging"), None)
        .await
        .unwrap();

    assert_eq!(
        backend.observer_api_url.as_str(),
        "https://observer.example.test/"
    );
    assert_eq!(backend.audience, "https://api.deslicer.ai");
    assert_eq!(backend.resolution_path, "installation_binding");
    assert!(!backend.proxy_mode);
}

#[tokio::test]
async fn resolve_proxy_mode_flag_is_parsed() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cli/resolve-backend"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "observer_api_url": "https://api.deslicer.ai/api/cli/observer/",
            "audience": "https://api.deslicer.ai",
            "resolution_path": "tenant_default",
            "proxy_mode": true
        })))
        .mount(&server)
        .await;

    let ctx = test_ctx(url::Url::parse(&server.uri()).unwrap(), None);
    let backend = resolver::resolve(&ctx, "jwt", CiPlatform::Github, None, None)
        .await
        .unwrap();

    assert!(backend.proxy_mode);
    assert_eq!(
        backend.observer_api_url.as_str(),
        "https://api.deslicer.ai/api/cli/observer/"
    );
}

#[tokio::test]
async fn resolve_short_circuit_without_http() {
    let server = MockServer::start().await;
    let override_url = url::Url::parse("https://observer.override.test/").unwrap();
    let ctx = test_ctx(
        url::Url::parse(&server.uri()).unwrap(),
        Some(override_url.clone()),
    );

    let backend = resolver::resolve(&ctx, "ignored", CiPlatform::Github, None, None)
        .await
        .unwrap();

    assert_eq!(backend.observer_api_url, override_url);
    assert_eq!(backend.resolution_path, "observer_url_override");
    assert_eq!(backend.audience, deslicer_cli::ci::AUDIENCE);
}

#[tokio::test]
async fn resolve_maps_401_to_exit_4() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cli/resolve-backend"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "detail": "invalid token"
        })))
        .mount(&server)
        .await;

    let ctx = test_ctx(url::Url::parse(&server.uri()).unwrap(), None);
    let err = resolver::resolve(&ctx, "bad", CiPlatform::Github, None, None)
        .await
        .unwrap_err();

    assert!(matches!(err, CliError::OidcRejected(_)));
    assert_eq!(err.exit_code(), 4);
}

#[tokio::test]
async fn resolve_maps_403_to_exit_5() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cli/resolve-backend"))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "detail": "repo not allowlisted"
        })))
        .mount(&server)
        .await;

    let ctx = test_ctx(url::Url::parse(&server.uri()).unwrap(), None);
    let err = resolver::resolve(&ctx, "jwt", CiPlatform::Github, None, None)
        .await
        .unwrap_err();

    assert!(matches!(err, CliError::RepoNotAllowlisted(_)));
    assert_eq!(err.exit_code(), 5);
}

#[tokio::test]
async fn resolve_maps_429_to_exit_9() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/cli/resolve-backend"))
        .respond_with(
            ResponseTemplate::new(429)
                .insert_header("Retry-After", "42")
                .set_body_json(serde_json::json!({ "detail": "slow down" })),
        )
        .mount(&server)
        .await;

    let ctx = test_ctx(url::Url::parse(&server.uri()).unwrap(), None);
    let err = resolver::resolve(&ctx, "jwt", CiPlatform::Github, None, None)
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        CliError::RateLimited {
            retry_after_secs: 42
        }
    ));
    assert_eq!(err.exit_code(), 9);
}

#[tokio::test]
async fn exchange_happy_path() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/auth/ci-oidc"))
        .and(header("Authorization", "Bearer ci-jwt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": "dap_tools_key",
            "token_type": "Bearer",
            "expires_in": 900,
            "scope": "tools"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let token = oidc_exchange::exchange(&base, "ci-jwt", CiPlatform::Github, Some("prod"))
        .await
        .unwrap();

    assert_eq!(token, "dap_tools_key");
}

#[tokio::test]
async fn exchange_maps_401_to_exit_4() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/auth/ci-oidc"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "detail": "rejected"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let err = oidc_exchange::exchange(&base, "bad", CiPlatform::Github, None)
        .await
        .unwrap_err();

    assert!(matches!(err, CliError::OidcRejected(_)));
    assert_eq!(err.exit_code(), 4);
}

#[tokio::test]
async fn direct_api_token_401_is_not_oidc() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/groups"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client =
        Client::new(base, TokenSource::static_token("bad-token".into())).with_api_token_auth();
    let err = client.list_groups().await.unwrap_err();

    assert!(matches!(err, CliError::ApiTokenRejected(_)));
    assert_eq!(err.exit_code(), 4);
    let text = err.to_string();
    assert!(text.contains("API token rejected"));
    assert!(text.contains("DESLICER_API_TOKEN"));
    assert!(!text.contains("OIDC"));
}

#[tokio::test]
async fn client_orchestrated_plan_passes_the_comparison_baseline_and_returns_both_ids() {
    let server = MockServer::start().await;
    let git_base_sha = "b".repeat(40);
    Mock::given(method("POST"))
        .and(path("/api/cli/observer/v1/plan"))
        .and(body_json(serde_json::json!({
            "environment": "staging",
            "target_group_id": "019f36d6-3f61-7eea-9417-7ac4a8a10f69",
            "git_base_sha": git_base_sha,
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "plan_id": "plan-external",
            "plan_row_id": "plan-row",
            "status": "draft",
            "compile": { "accepted": true }
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/api/cli/observer/", server.uri())).unwrap();
    let client = Client::new(base, "ci-jwt".to_string());
    let created = client
        .create_plan_orchestrated_with_baseline(
            Some("staging"),
            Some("019f36d6-3f61-7eea-9417-7ac4a8a10f69"),
            Some(&git_base_sha),
        )
        .await
        .unwrap();

    assert_eq!(created.plan_id, "plan-external");
    assert_eq!(created.plan_row_id.as_deref(), Some("plan-row"));
    assert_eq!(created.status, "draft");
}

#[tokio::test]
async fn client_execute_parses_execution_queued() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/plans/plan-external/execute"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "execution_id": "exec-1",
            "plan_id": "plan-external",
            "status": "queued",
            "jobs_total": 4
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let queued = client.execute("plan-external").await.unwrap();

    assert_eq!(queued.execution_id, "exec-1");
    assert_eq!(queued.jobs_total, 4);
}

#[tokio::test]
async fn client_list_plan_executions_and_retry_job() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/plan-external/executions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "executions": [{
                "execution_id": "exec-9",
                "status": "failed",
                "jobs_total": 1,
                "jobs_succeeded": 0,
                "jobs_failed": 1,
                "jobs": [{
                    "id": "job-1",
                    "status": "failed",
                    "retry_count": 1,
                    "host": "idx-1"
                }]
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/executions/exec-9"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "execution_id": "exec-9",
            "status": "failed",
            "jobs_total": 1,
            "jobs_succeeded": 0,
            "jobs_failed": 1,
            // Observer `JobSummary` shape: `job_id` + `hostname`.
            "jobs": [{
                "job_id": "job-1",
                "status": "failed",
                "attempt": 2,
                "retry_count": 1,
                "hostname": "idx-1",
                "failure_reason": "timeout"
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/executions/exec-9/jobs/job-1/retry"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "execution_id": "exec-9",
            "job_id": "job-1",
            "status": "queued",
            "message": "Job re-queued"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/plans/plan-external/retry"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "execution_id": "exec-10",
            "plan_id": "plan-external",
            "status": "queued",
            "jobs_total": 1
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let listed = client.list_plan_executions("plan-external").await.unwrap();
    assert_eq!(listed[0].execution_id, "exec-9");
    assert_eq!(listed[0].jobs[0].retry_count, 1);

    let summary = client.get_execution("exec-9").await.unwrap();
    assert_eq!(summary.jobs.len(), 1);

    assert_eq!(summary.jobs[0].id, "job-1");
    assert_eq!(summary.jobs[0].host.as_deref(), Some("idx-1"));
    assert_eq!(summary.jobs[0].attempt, Some(2));

    let job = client.retry_execution_job("exec-9", "job-1").await.unwrap();
    assert_eq!(job.id, "job-1");
    assert_eq!(job.status, "queued");

    let queued = client.retry_plan("plan-external").await.unwrap();
    assert_eq!(queued.execution_id, "exec-10");
}

#[tokio::test]
async fn client_revert_parses_pending_inverse_plan() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/plans/plan-done/revert"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "success": true,
            "message": "ok",
            "plan": {
                "id": "row-revert",
                "plan_id": "plan-revert",
                "status": "pending_approval",
                "name": "revert of plan-done"
            }
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let plan = client.revert("plan-done").await.unwrap();

    assert_eq!(plan.external_id(), "plan-revert");
    assert_eq!(plan.status, "pending_approval");
}

#[tokio::test]
async fn client_progress_parses_real_shape() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/plan-external/progress"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "plan_id": "plan-external",
            "progress_status": "partial",
            "total_items": 8,
            "fully_completed_items": 3,
            "total_host_items": 24
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let progress = client.progress("plan-external").await.unwrap();

    assert_eq!(progress.progress_status, "partial");
    assert!(!progress.is_terminal());
    assert_eq!(progress.total_items, 8);
    assert_eq!(progress.fully_completed_items, 3);
}

#[tokio::test]
async fn client_entitlement_403_stops_plan_and_execution_requests_without_retry() {
    for (reason, code) in [
        (
            "splunk_detection_as_code_unlicensed",
            "entitlement.detection_as_code_unlicensed",
        ),
        ("entitlement_blocked", "entitlement.blocked"),
    ] {
        let server = MockServer::start().await;
        for (verb, route) in [
            ("POST", "/api/v1/plans"),
            ("GET", "/api/v1/plans/plan-x"),
            ("POST", "/api/v1/plans/plan-x/approve"),
            ("POST", "/api/v1/plans/plan-x/execute"),
            ("POST", "/api/v1/plans/plan-x/retry"),
        ] {
            Mock::given(method(verb))
                .and(path(route))
                .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
                    "error": reason,
                    "message": "reviewer environment fixture-private-marker"
                })))
                .expect(1)
                .mount(&server)
                .await;
        }
        let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
        let client = Client::new(base, "fixture-token".to_string()).with_api_token_auth();
        let errors = [
            client
                .create_plan_from_git(
                    "https://example.invalid/fixture/repo",
                    "0123456789abcdef0123456789abcdef01234567",
                    "fixture-group",
                    None,
                )
                .await
                .unwrap_err(),
            client.get_plan("plan-x").await.unwrap_err(),
            client.approve("plan-x").await.unwrap_err(),
            client.execute("plan-x").await.unwrap_err(),
            client.retry_plan("plan-x").await.unwrap_err(),
        ];
        for err in errors {
            let envelope = deslicer_cli::reporting::cli_error_json(&err);
            assert_eq!(envelope["error"]["code"], code);
            assert_eq!(err.exit_code(), 1);
            assert!(!err.retryable());
            assert!(!envelope.to_string().contains("fixture-private-marker"));
        }
        server.verify().await;
    }
}

#[tokio::test]
async fn client_approve_mfa_403_maps_to_exit_12() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/plans/plan-x/approve"))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "error": "mfa_required",
            "message": "Plan approval requires a verified human identity"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let err = client.approve("plan-x").await.unwrap_err();

    assert!(matches!(err, CliError::HumanApprovalRequired(_)));
    assert_eq!(err.exit_code(), 12);
}

#[tokio::test]
async fn client_retries_503_then_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/plan-retry"))
        .respond_with(
            ResponseTemplate::new(503).set_body_json(serde_json::json!({ "detail": "busy" })),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v1/plans/plan-retry"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "plan-retry",
            "status": "approved"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let plan = client.get_plan("plan-retry").await.unwrap();

    assert_eq!(plan.id, "plan-retry");
    assert_eq!(plan.status, "approved");
}

#[tokio::test]
async fn client_get_plan_404_maps_to_exit_11() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/missing"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "detail": "not found"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let err = client.get_plan("missing").await.unwrap_err();

    assert!(matches!(err, CliError::PlanNotFound(_)));
    assert_eq!(err.exit_code(), 11);
    // Exit-11 envelopes must carry hint + next_command (issue #260).
    let envelope = deslicer_cli::reporting::cli_error_json(&err);
    assert_eq!(envelope["error"]["code"], "plan.not_found");
    assert_eq!(envelope["error"]["next_command"], "deslicer change list");
    assert_eq!(envelope["error"]["hint"], "check the plan id or list plans");
}

#[tokio::test]
async fn client_preserves_proxy_path_prefix_without_trailing_slash() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/cli/observer/api/v1/groups"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .expect(1)
        .mount(&server)
        .await;

    // No trailing slash — Url::join would otherwise drop `observer`.
    let base = url::Url::parse(&format!("{}/api/cli/observer", server.uri())).unwrap();
    assert!(
        !base.as_str().ends_with('/'),
        "repro requires a base without trailing slash"
    );
    let client = Client::new(base, "tools-token".to_string());
    let groups = client.list_groups().await.expect("groups");
    assert!(groups.is_empty());
}

#[tokio::test]
async fn client_catalog_404_maps_to_exit_15_not_plan_not_found() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/catalog"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "detail": "Not Found"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let err = client.list_catalog().await.unwrap_err();

    assert!(
        matches!(err, CliError::EndpointNotAvailable(_)),
        "expected EndpointNotAvailable, got {err:?}"
    );
    assert_eq!(err.exit_code(), 15);
    assert!(!err.to_string().contains("plan not found"));
    // Exit-15 envelopes must carry hint + next_command (issue #248).
    let envelope = deslicer_cli::reporting::cli_error_json(&err);
    assert_eq!(envelope["error"]["code"], "endpoint.not_available");
    assert_eq!(envelope["error"]["next_command"], "deslicer auth status");
    assert!(envelope["error"]["hint"].is_string());
}

#[tokio::test]
async fn client_plan_executions_404_maps_to_exit_15() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/done/executions"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "detail": "Not Found"
        })))
        .mount(&server)
        .await;

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let client = Client::new(base, "tools-token".to_string());
    let err = client.list_plan_executions("done").await.unwrap_err();

    assert!(matches!(err, CliError::EndpointNotAvailable(_)));
    assert_eq!(err.exit_code(), 15);
}

/// Proxy mode: an expired CI OIDC JWT triggers a 401; the client must fetch
/// a fresh JWT from the CI platform token service and retry once.
#[tokio::test]
async fn client_refreshes_ci_jwt_on_401() {
    let _guard = ENV_LOCK.lock().unwrap();

    let server = MockServer::start().await;

    // GitHub Actions OIDC token service.
    Mock::given(method("GET"))
        .and(path("/gh-oidc"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "value": "fresh-jwt"
        })))
        .mount(&server)
        .await;

    // Observer/proxy: reject the stale JWT, accept the fresh one.
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/plan-1"))
        .and(header("Authorization", "Bearer stale-jwt"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "detail": "token expired"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/plans/plan-1"))
        .and(header("Authorization", "Bearer fresh-jwt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "plan-1",
            "status": "pending_approval"
        })))
        .mount(&server)
        .await;

    std::env::set_var(
        "ACTIONS_ID_TOKEN_REQUEST_URL",
        format!("{}/gh-oidc?dummy=1", server.uri()),
    );
    std::env::set_var("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "runner-token");

    let base = url::Url::parse(&format!("{}/", server.uri())).unwrap();
    let tokens = TokenSource::ci_oidc(CiPlatform::Github, Some("stale-jwt".to_string()));
    let client = Client::new(base, tokens);

    let plan = client.get_plan("plan-1").await.unwrap();

    std::env::remove_var("ACTIONS_ID_TOKEN_REQUEST_URL");
    std::env::remove_var("ACTIONS_ID_TOKEN_REQUEST_TOKEN");

    assert_eq!(plan.status, "pending_approval");
}

#[test]
fn repo_from_github_env_when_set() {
    let _guard = ENV_LOCK.lock().unwrap();
    std::env::set_var("GITHUB_REPOSITORY", "org/repo");
    let server = tokio::runtime::Runtime::new().unwrap();
    server.block_on(async {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/resolve-backend"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "observer_api_url": "https://observer.example.test/",
                "audience": "https://api.deslicer.ai",
                "resolution_path": "binding"
            })))
            .mount(&mock)
            .await;

        let ctx = test_ctx(url::Url::parse(&mock.uri()).unwrap(), None);
        resolver::resolve(&ctx, "jwt", CiPlatform::Github, None, None)
            .await
            .unwrap();
    });
    std::env::remove_var("GITHUB_REPOSITORY");
}
