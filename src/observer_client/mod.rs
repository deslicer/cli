//! HTTP client for the Observer API, reached either directly (mgmt plane)
//! or through the deslicer-ai CI proxy (`/api/cli/observer/…`).
//!
//! The client is contract-agnostic about the base URL: `http::join_api_path`
//! preserves a path prefix whether or not the base ends with `/`, so the same
//! request paths work for a direct Observer root and the DAI CLI proxy.

mod acs;
mod app_provenance;
mod bootstrap;
mod catalog;
mod change_management;
mod declared;
mod direct_create;
mod enrollment;
mod http_errors;
mod inventory;
mod license;
mod mappings;
mod registry;
mod remediate;
mod repo;
mod types;
mod upgrade;

pub use acs::{
    validate_acs_environment, AcsCredential, AcsObserveReport, AcsObservedObject,
    AcsProjectPlanApp, AcsProjectPlanOutcome, AcsProjectPlanRequest, AcsStack,
    CredentialTestResult, SplunkCredential,
};
pub use app_provenance::{
    flatten_installed, AdoptAppRequest, AdoptedApp, AppHostRef, InsightsApp, InventoryApp,
};
pub use catalog::CatalogEntry;
pub use license::{LicenseBindResult, LicenseStatus};
pub use mappings::{find_mapping, EnvironmentAppMapping, MappingUpsert};
pub use registry::{parse_registry_app_ref, registry_source_reference, RegistryAppRef};
pub use remediate::{RemediateAnalysis, RemediateDraft};
pub use upgrade::{
    resolve_targets, EnrolledHost, UpgradePlanCreated, UpgradePreview, UpgradeReadiness,
    UpgradeRollingRequest, UpgradeWave, UPGRADE_FAMILIES, UPGRADE_ROLE_GROUPS,
};

pub use bootstrap::{
    BootstrapTemplateFile, BootstrapTemplates, CreateEnvironmentBindingRequest, GithubInstallation,
};
pub use declared::{
    AssignHostRequest, CreateDeclaredHostRequest, DeclaredHost, InventoryAssignmentResponse,
};
pub use enrollment::{
    CreateEnrollmentTokenRequest, CreateEnrollmentTokenResponse, EnrollmentTokenSummary,
    ListEnrollmentTokensResponse,
};
pub use inventory::InventoryGroup;
pub use repo::{GithubRepoRow, ListReposResponse, ProvisionRepoRequest, ProvisionRepoResponse};
pub use types::{
    BundleUploaded, ChangePlan, ExecutionJob, ExecutionQueued, ExecutionSummary, HostGroup,
    OrchestratedPlan, PlanProgress, PlanValidationFinding, PlanValidationReport,
};

use http_errors::{
    is_retryable_status, map_observer_error_with_auth, parse_retry_after_header, retry_delay,
    AuthRejectionKind,
};

pub(crate) use http_errors::{error_message, parse_retry_after_header as retry_after_header};
use reqwest::Method;
use serde::{Deserialize, Serialize};

use crate::errors::CliError;
use crate::token_source::TokenSource;

pub struct Client {
    base: url::Url,
    tokens: TokenSource,
    http: reqwest::Client,
    ci_platform: Option<crate::ci::CiPlatform>,
    environment: Option<String>,
    auth_rejection: AuthRejectionKind,
    /// Sent as `Idempotency-Key` on plan-create POSTs when set (#228).
    idempotency_key: Option<String>,
}

impl Client {
    /// 40 pages of 50 rows. Past this the filtered scan stops instead of
    /// handing back a cursor that restarts from offset 0.
    const FILTERED_SCAN_MAX_PAGES: u32 = 40;

    pub fn new(base: url::Url, tokens: impl Into<TokenSource>) -> Self {
        Self {
            base,
            tokens: tokens.into(),
            http: crate::http::client(),
            ci_platform: None,
            environment: None,
            auth_rejection: AuthRejectionKind::Oidc,
            idempotency_key: None,
        }
    }

    pub fn with_ci_platform(mut self, platform: crate::ci::CiPlatform) -> Self {
        self.ci_platform = Some(platform);
        self
    }

    /// Attach `?environment=<env>` to every request. The CI proxy uses it to
    /// pick the environment binding for lifecycle actions; Observer handlers
    /// ignore unknown query params.
    pub fn with_environment(mut self, environment: Option<String>) -> Self {
        self.environment = environment;
        self
    }

    /// Label Observer 401s as API-token failures (direct URL + `DESLICER_API_TOKEN`).
    pub fn with_api_token_auth(mut self) -> Self {
        self.auth_rejection = AuthRejectionKind::ApiToken;
        self
    }

    /// Attach an `Idempotency-Key` on plan-create POSTs only (#228).
    /// Follow-up mutating calls (upload, compile, project-plan) omit the header.
    pub fn with_idempotency_key(mut self, key: Option<String>) -> Self {
        self.idempotency_key = key.filter(|k| !k.trim().is_empty());
        self
    }

    pub(crate) fn map_http_error(
        &self,
        status: reqwest::StatusCode,
        body: &str,
        retry_after_secs: Option<u64>,
        request_path: &str,
    ) -> CliError {
        map_observer_error_with_auth(
            status,
            body,
            retry_after_secs,
            self.auth_rejection,
            request_path,
        )
    }

    /// CI proxy: create a draft plan bound to this repo/commit and trigger
    /// the ephemeral compile-runner.
    pub async fn create_plan_orchestrated(
        &self,
        environment: Option<&str>,
        target_group_id: Option<&str>,
    ) -> Result<OrchestratedPlan, CliError> {
        self.create_plan_orchestrated_with_baseline(environment, target_group_id, None)
            .await
    }

    pub async fn create_plan_orchestrated_with_baseline(
        &self,
        environment: Option<&str>,
        target_group_id: Option<&str>,
        git_base_sha: Option<&str>,
    ) -> Result<OrchestratedPlan, CliError> {
        #[derive(Serialize)]
        struct Body<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            environment: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            target_group_id: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            git_base_sha: Option<&'a str>,
        }

        let body = Body {
            environment,
            target_group_id,
            git_base_sha,
        };
        self.request_json(Method::POST, "v1/plan", Some(&body))
            .await
    }

    /// CI proxy: trigger a dry-run compile for an existing plan.
    /// `plan_row_id` is the internal row id (the compile endpoint's key).
    pub async fn verify_plan_orchestrated(
        &self,
        plan_row_id: &str,
        git_ref: Option<&str>,
    ) -> Result<(), CliError> {
        #[derive(Serialize)]
        struct Body<'a> {
            plan_id: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            git_ref: Option<&'a str>,
        }

        let body = Body {
            plan_id: plan_row_id,
            git_ref,
        };
        let resp: types::OrchestrationVerifyResponse = self
            .request_json(Method::POST, "v1/plan/verify", Some(&body))
            .await?;
        if resp.accepted && resp.dry_run {
            Ok(())
        } else {
            Err(CliError::Other("compile dry-run was not accepted".into()))
        }
    }

    /// Direct mode: upload a source bundle (gzip bytes) for GitHub-App-free
    /// compilation. The declared SHA-256 is verified server-side
    /// (REQ-SIGN-008).
    pub async fn upload_bundle(
        &self,
        bytes: Vec<u8>,
        sha256: &str,
        source_label: Option<&str>,
    ) -> Result<BundleUploaded, CliError> {
        let url = self.request_url("api/v1/plan-sources/bundles")?;
        let bearer = self.tokens.bearer().await?;

        let mut req = self
            .http
            .post(url)
            .header("Authorization", format!("Bearer {bearer}"))
            .header("Content-Type", "application/gzip")
            .header("X-Bundle-Sha256", sha256);
        if let Some(label) = source_label {
            req = req.header("X-Bundle-Source-Label", label);
        }

        let response = req
            .body(bytes)
            .send()
            .await
            .map_err(|e| CliError::Transport(e.to_string()))?;

        let status = response.status();
        let retry_after = parse_retry_after_header(response.headers());
        let body = response
            .bytes()
            .await
            .map_err(|e| CliError::Transport(e.to_string()))?;

        if !status.is_success() {
            let body_text = String::from_utf8_lossy(&body).into_owned();
            return Err(self.map_http_error(
                status,
                &body_text,
                retry_after,
                "api/v1/plan-sources/bundles",
            ));
        }

        serde_json::from_slice(&body)
            .map_err(|e| CliError::Transport(format!("invalid bundle upload JSON: {e}")))
    }

    /// Direct mode: trigger the compile-runner for a plan (internal row id).
    /// For bundle-sourced plans the `git_ref` is a placeholder — the source
    /// is pinned by the bundle digest, not a git ref.
    pub async fn trigger_compile(&self, plan_row_id: &str, git_ref: &str) -> Result<(), CliError> {
        self.trigger_compile_with_clone_token(plan_row_id, git_ref, None)
            .await
    }

    /// Trigger the compile-runner, optionally forwarding the CI job's own git
    /// credential so Observer can clone a private repository it has no GitHub App
    /// installation for.
    ///
    /// Observer never persists the token: it lives in memory for one request and
    /// reaches the runner only as a container environment variable.
    pub async fn trigger_compile_with_clone_token(
        &self,
        plan_row_id: &str,
        git_ref: &str,
        clone_token: Option<&crate::clone_token::CloneToken>,
    ) -> Result<(), CliError> {
        #[derive(Serialize)]
        struct Body<'a> {
            git_ref: &'a str,
            /// Omitted entirely when absent so Observer keeps using its own
            /// credential rather than seeing an explicit null.
            #[serde(skip_serializing_if = "Option::is_none")]
            clone_token: Option<&'a str>,
        }

        let path = format!("api/v1/runners/compile/{plan_row_id}");
        let _: serde_json::Value = self
            .request_json(
                Method::POST,
                &path,
                Some(&Body {
                    git_ref,
                    clone_token: clone_token.map(|t| t.expose_secret()),
                }),
            )
            .await?;
        Ok(())
    }

    /// Lookup by external plan id (UUID v4).
    pub async fn get_plan(&self, plan_id: &str) -> Result<ChangePlan, CliError> {
        let path = format!("api/v1/plans/{plan_id}");
        self.get_json(&path).await
    }

    /// Trigger DAI-owned validation through the authenticated CLI proxy.
    pub async fn validate_plan(
        &self,
        plan_id: &str,
        force: bool,
    ) -> Result<PlanValidationReport, CliError> {
        #[derive(Serialize)]
        struct Body {
            force: bool,
        }

        let path = format!("v1/plans/{plan_id}/validation");
        let response: types::PlanValidationEnvelope = self
            .request_json(Method::POST, &path, Some(&Body { force }))
            .await?;
        Ok(response.report)
    }

    /// Read a report through the DAI CLI proxy.
    pub async fn get_plan_validation(
        &self,
        plan_id: &str,
    ) -> Result<PlanValidationReport, CliError> {
        let path = format!("v1/plans/{plan_id}/validation");
        let response: types::PlanValidationEnvelope = self.get_json(&path).await?;
        Ok(response.report)
    }

    /// Read a report directly from Observer with a read/tools/admin API key.
    pub async fn get_plan_validation_direct(
        &self,
        plan_id: &str,
    ) -> Result<PlanValidationReport, CliError> {
        let path = format!("api/v1/plans/{plan_id}/validation");
        self.get_json(&path).await
    }

    pub async fn list_plans(&self, environment: Option<&str>) -> Result<Vec<ChangePlan>, CliError> {
        let mut path = "api/v1/plans".to_string();
        if let Some(env) = environment {
            let encoded = url::form_urlencoded::byte_serialize(env.as_bytes()).collect::<String>();
            path.push_str(&format!("?environment={encoded}"));
        }
        self.get_plans(&path).await
    }

    /// Paginated plan list for `change list` (#224).
    ///
    /// Observer `GET api/v1/plans` accepts only `limit` + `offset` and returns a
    /// bare array plus `X-Total-Count`. CLI `--cursor` is that offset encoded as
    /// a decimal string. Without `--limit`/`--cursor`, all pages are fetched so
    /// the default is not a silent truncate. `--status` / `--since` are not
    /// Observer list params — when set, the CLI fetches all pages and filters
    /// client-side, then optionally pages.
    pub async fn list_plans_page(
        &self,
        status: Option<&str>,
        since: Option<&str>,
        filter: Option<&str>,
        page: &crate::pagination::PageArgs,
    ) -> Result<crate::pagination::Page<ChangePlan>, CliError> {
        if status.is_some() || since.is_some() || filter.is_some() {
            if page.wants_paging() {
                return self
                    .fetch_filtered_plans_page(
                        status,
                        since,
                        filter,
                        page,
                        Self::FILTERED_SCAN_MAX_PAGES,
                    )
                    .await;
            }
            let all = self.fetch_all_plans_pages().await?;
            let filtered = filter_plans(&all, status, since, filter);
            return crate::pagination::page_slice(&filtered, page).map_err(CliError::InvalidInput);
        }
        if !page.wants_paging() {
            let all = self.fetch_all_plans_pages().await?;
            return Ok(crate::pagination::Page::full(all));
        }

        let limit = page.effective_limit();
        let offset = crate::pagination::cursor_to_offset(page.cursor.as_deref())
            .map_err(CliError::InvalidInput)?;
        let query = crate::pagination::query_pairs(page, &[]).map_err(CliError::InvalidInput)?;
        let path = format!("api/v1/plans{query}");
        let (bytes, headers) = self
            .request_bytes_with_headers(Method::GET, &path, None::<&()>)
            .await?;
        let (raw_items, server_cursor, body_total) =
            crate::pagination::parse_list_payload(&bytes).map_err(CliError::Transport)?;
        let plans: Vec<ChangePlan> = raw_items
            .into_iter()
            .map(|v| serde_json::from_value(v).map_err(|e| CliError::Transport(e.to_string())))
            .collect::<Result<_, _>>()?;
        let total = crate::pagination::total_from_headers(&headers).or(body_total);

        // Optional object shape with server-driven cursor (forward-compat).
        if server_cursor.is_some() {
            return Ok(crate::pagination::Page {
                items: plans,
                next_cursor: server_cursor,
                total,
                partial: false,
            });
        }

        // Legacy Observer that ignores limit/offset and dumps the full array.
        if plans.len() > limit as usize {
            return crate::pagination::page_slice(&plans, page).map_err(CliError::InvalidInput);
        }

        let next_cursor = crate::pagination::next_offset_cursor(offset, plans.len(), limit, total);
        Ok(crate::pagination::Page {
            items: plans,
            next_cursor,
            total,
            partial: false,
        })
    }

    /// Client-side `--status` / `--since` / `--filter` with `--limit`.
    ///
    /// Observer has no status query, but it does honour `limit`/`offset`. Scan
    /// pages of 50 and stop once the requested filtered page is filled, instead
    /// of downloading the tenant at `--limit` 500.
    async fn fetch_filtered_plans_page(
        &self,
        status: Option<&str>,
        since: Option<&str>,
        filter: Option<&str>,
        page: &crate::pagination::PageArgs,
        max_pages: u32,
    ) -> Result<crate::pagination::Page<ChangePlan>, CliError> {
        const PAGE: u32 = 50;
        let skip = crate::pagination::cursor_to_offset(page.cursor.as_deref())
            .map_err(CliError::InvalidInput)?;
        let limit = u64::from(page.effective_limit());
        let need = skip.saturating_add(limit);
        let mut matched = Vec::new();
        let mut offset: u64 = 0;
        let mut exhausted = false;
        let mut pages = 0u32;
        for _ in 0..max_pages {
            pages = pages.saturating_add(1);
            let args = crate::pagination::PageArgs {
                limit: Some(PAGE),
                cursor: Some(offset.to_string()),
            };
            let query =
                crate::pagination::query_pairs(&args, &[]).map_err(CliError::InvalidInput)?;
            let path = format!("api/v1/plans{query}");
            let (bytes, _) = self
                .request_bytes_with_headers(Method::GET, &path, None::<&()>)
                .await?;
            let (raw_items, _, _) =
                crate::pagination::parse_list_payload(&bytes).map_err(CliError::Transport)?;
            let plans: Vec<ChangePlan> = raw_items
                .into_iter()
                .map(|v| serde_json::from_value(v).map_err(|e| CliError::Transport(e.to_string())))
                .collect::<Result<_, _>>()?;
            let got = plans.len() as u64;
            matched.extend(filter_plans(&plans, status, since, filter));
            offset = offset.saturating_add(got);
            if got == 0 || got < u64::from(PAGE) {
                exhausted = true;
                break;
            }
            if matched.len() as u64 >= need {
                break;
            }
        }
        let start = skip as usize;
        let items: Vec<ChangePlan> = matched
            .iter()
            .skip(start)
            .take(limit as usize)
            .cloned()
            .collect();
        let consumed = skip.saturating_add(items.len() as u64);
        // The cursor counts filtered matches and the next call scans from raw
        // offset 0 again. Once the page cap is hit before the page fills, that
        // cursor can never advance, so drop it and mark the page partial.
        let scan_capped = !exhausted && pages >= max_pages && (matched.len() as u64) < need;
        let next_cursor = if scan_capped || (exhausted && consumed >= matched.len() as u64) {
            None
        } else {
            Some(crate::pagination::offset_to_cursor(consumed))
        };
        Ok(crate::pagination::Page {
            items,
            next_cursor,
            total: if exhausted {
                Some(matched.len() as u64)
            } else {
                None
            },
            partial: scan_capped,
        })
    }

    /// Walk `GET api/v1/plans` with limit/offset until `X-Total-Count` (or short page).
    async fn fetch_all_plans_pages(&self) -> Result<Vec<ChangePlan>, CliError> {
        const PAGE: u32 = crate::pagination::MAX_LIMIT;
        const MAX_PAGES: u32 = 40;
        let mut all = Vec::new();
        let mut offset: u64 = 0;
        for _ in 0..MAX_PAGES {
            let args = crate::pagination::PageArgs {
                limit: Some(PAGE),
                cursor: Some(offset.to_string()),
            };
            let query =
                crate::pagination::query_pairs(&args, &[]).map_err(CliError::InvalidInput)?;
            let path = format!("api/v1/plans{query}");
            let (bytes, headers) = self
                .request_bytes_with_headers(Method::GET, &path, None::<&()>)
                .await?;
            let (raw_items, _, body_total) =
                crate::pagination::parse_list_payload(&bytes).map_err(CliError::Transport)?;
            let plans: Vec<ChangePlan> = raw_items
                .into_iter()
                .map(|v| serde_json::from_value(v).map_err(|e| CliError::Transport(e.to_string())))
                .collect::<Result<_, _>>()?;
            let got = plans.len() as u64;
            let total = crate::pagination::total_from_headers(&headers).or(body_total);
            all.extend(plans);
            offset = offset.saturating_add(got);
            let done = got == 0 || got < u64::from(PAGE) || total.is_some_and(|t| offset >= t);
            if done {
                break;
            }
        }
        Ok(all)
    }

    pub async fn approve(&self, plan_id: &str) -> Result<ChangePlan, CliError> {
        let path = format!("api/v1/plans/{plan_id}/approve");
        self.post_change_plan_mutation(&path).await
    }

    /// Create a Pending inverse plan from a completed plan (never auto-approves).
    pub async fn revert(&self, plan_id: &str) -> Result<ChangePlan, CliError> {
        let path = format!("api/v1/plans/{plan_id}/revert");
        self.post_change_plan_mutation(&path).await
    }

    pub async fn reject(&self, plan_id: &str, reason: &str) -> Result<ChangePlan, CliError> {
        #[derive(Serialize)]
        struct RejectBody<'a> {
            reason: &'a str,
        }
        let path = format!("api/v1/plans/{plan_id}/reject");
        let bytes = self
            .request_bytes(Method::POST, &path, Some(&RejectBody { reason }))
            .await?;
        parse_change_plan_body(&bytes)
    }

    /// Observer approve/reject return `{ success, message, plan }`, not a bare plan.
    async fn post_change_plan_mutation(&self, path: &str) -> Result<ChangePlan, CliError> {
        let bytes = self.request_bytes(Method::POST, path, None::<&()>).await?;
        parse_change_plan_body(&bytes)
    }

    /// Queue execution of an approved plan (external plan id).
    pub async fn execute(&self, plan_id: &str) -> Result<ExecutionQueued, CliError> {
        let path = format!("api/v1/plans/{plan_id}/execute");
        self.request_json(Method::POST, &path, None::<&()>).await
    }

    /// Item-completion progress for a plan (external plan id).
    pub async fn progress(&self, plan_id: &str) -> Result<PlanProgress, CliError> {
        let path = format!("api/v1/plans/{plan_id}/progress");
        self.get_json(&path).await
    }

    /// Execution rollout summary (execution id from `execute`).
    pub async fn get_execution(&self, execution_id: &str) -> Result<ExecutionSummary, CliError> {
        let path = format!("api/v1/executions/{execution_id}");
        self.get_json(&path).await
    }

    /// Recent executions for a plan (newest first when the server orders that way).
    pub async fn list_plan_executions(
        &self,
        plan_id: &str,
    ) -> Result<Vec<ExecutionSummary>, CliError> {
        #[derive(Deserialize)]
        struct ListExecutionsResponse {
            #[serde(default)]
            executions: Vec<ExecutionSummary>,
        }
        let path = format!("api/v1/plans/{plan_id}/executions");
        let resp: ListExecutionsResponse = self.get_json(&path).await?;
        Ok(resp.executions)
    }

    /// Retry all failed jobs for a plan (`POST /api/v1/plans/{id}/retry`).
    pub async fn retry_plan(&self, plan_id: &str) -> Result<ExecutionQueued, CliError> {
        let path = format!("api/v1/plans/{plan_id}/retry");
        self.request_json(Method::POST, &path, None::<&()>).await
    }

    /// Retry one execution job (`POST /api/v1/executions/{id}/jobs/{job_id}/retry`).
    pub async fn retry_execution_job(
        &self,
        execution_id: &str,
        job_id: &str,
    ) -> Result<ExecutionJob, CliError> {
        let path = format!("api/v1/executions/{execution_id}/jobs/{job_id}/retry");
        self.request_json(Method::POST, &path, None::<&()>).await
    }

    /// Dry-run diff persisted by the compile-runner (internal plan row id).
    pub async fn get_dry_run_diff(&self, plan_row_id: &str) -> Result<serde_json::Value, CliError> {
        let path = format!("api/v1/plans/{plan_row_id}/diff");
        self.get_json(&path).await
    }

    /// Identity probe (`GET api/v1/me`) for `auth whoami` (issue #209).
    ///
    /// Unlike `list_groups`, this is not a resource-scoped inventory read, so a
    /// valid but narrowly scoped API key should not be mistaken for a rejected
    /// token when groups listing would 403.
    pub async fn get_me(&self) -> Result<serde_json::Value, CliError> {
        self.get_json("api/v1/me").await
    }

    /// Cheap authenticated read used when `GET /me` is not on this Observer (issue #265).
    pub async fn probe_groups_auth(&self) -> Result<(), CliError> {
        self.get_json::<serde_json::Value>("api/v1/groups?limit=1")
            .await
            .map(|_| ())
    }

    /// Host groups for `change plan --target-group`.
    pub async fn list_groups(&self) -> Result<Vec<HostGroup>, CliError> {
        self.get_json("api/v1/groups").await
    }

    /// Ansible inventory groups from `GET /api/v1/inventory`.
    pub async fn list_inventory(&self) -> Result<Vec<InventoryGroup>, CliError> {
        let inventory: inventory::AnsibleInventory = self.get_json("api/v1/inventory").await?;
        Ok(inventory.into_groups())
    }

    /// Create or reuse a declared host (`POST /api/v1/hosts/declared`).
    pub async fn create_declared_host(
        &self,
        body: &CreateDeclaredHostRequest<'_>,
    ) -> Result<DeclaredHost, CliError> {
        self.request_json(Method::POST, "api/v1/hosts/declared", Some(body))
            .await
    }

    /// Assign a host to an Ansible inventory group (`POST /api/v1/inventory/assign`).
    pub async fn assign_inventory_host(
        &self,
        body: &AssignHostRequest,
    ) -> Result<InventoryAssignmentResponse, CliError> {
        self.request_json(Method::POST, "api/v1/inventory/assign", Some(body))
            .await
    }

    pub async fn fetch_bootstrap_templates(
        &self,
        provider: &str,
    ) -> Result<BootstrapTemplates, CliError> {
        let path = format!("api/v1/bootstrap-templates?provider={provider}");
        self.get_json(&path).await
    }

    pub async fn list_github_installations(&self) -> Result<Vec<GithubInstallation>, CliError> {
        #[derive(Deserialize)]
        struct ListInstallationsResponse {
            installations: Vec<GithubInstallation>,
        }
        let resp: ListInstallationsResponse =
            self.get_json("api/v1/admin/github-installations").await?;
        Ok(resp.installations)
    }

    pub async fn create_environment_binding(
        &self,
        body: &CreateEnvironmentBindingRequest,
    ) -> Result<bool, CliError> {
        let (status, body_text) = self
            .request_status(
                Method::POST,
                "api/v1/admin/ci-environment-bindings",
                Some(body),
            )
            .await?;
        if status.is_success() {
            return Ok(false);
        }
        if status == reqwest::StatusCode::CONFLICT {
            return Ok(true);
        }
        Err(self.map_http_error(
            status,
            &body_text,
            None,
            "api/v1/admin/ci-environment-bindings",
        ))
    }

    pub async fn create_enrollment_token(
        &self,
        body: &CreateEnrollmentTokenRequest,
    ) -> Result<CreateEnrollmentTokenResponse, CliError> {
        self.request_json(Method::POST, "api/v1/enrollment-tokens", Some(body))
            .await
    }

    pub async fn list_enrollment_tokens(&self) -> Result<ListEnrollmentTokensResponse, CliError> {
        self.get_json("api/v1/enrollment-tokens").await
    }

    pub async fn revoke_enrollment_token(&self, jti: &uuid::Uuid) -> Result<(), CliError> {
        let path = format!("api/v1/enrollment-tokens/{jti}");
        self.request_bytes(Method::DELETE, &path, None::<&()>)
            .await?;
        Ok(())
    }

    pub(crate) async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
    ) -> Result<T, CliError> {
        self.request_json(Method::GET, path, None::<&()>).await
    }

    async fn get_plans(&self, path: &str) -> Result<Vec<ChangePlan>, CliError> {
        let bytes = self.request_bytes(Method::GET, path, None::<&()>).await?;
        if let Ok(plans) = serde_json::from_slice::<Vec<ChangePlan>>(&bytes) {
            return Ok(plans);
        }
        #[derive(Deserialize)]
        struct PlansWrapper {
            plans: Vec<ChangePlan>,
        }
        serde_json::from_slice::<PlansWrapper>(&bytes)
            .map(|w| w.plans)
            .map_err(|e| CliError::Transport(format!("invalid plans JSON: {e}")))
    }

    pub(crate) async fn request_json<T, B>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T, CliError>
    where
        T: for<'de> Deserialize<'de>,
        B: Serialize + ?Sized,
    {
        let bytes = self.request_bytes(method, path, body).await?;
        serde_json::from_slice(&bytes)
            .map_err(|e| CliError::Transport(format!("invalid JSON response: {e}")))
    }

    pub(crate) async fn request_bytes<B>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<Vec<u8>, CliError>
    where
        B: Serialize + ?Sized,
    {
        let (bytes, _) = self.request_bytes_with_headers(method, path, body).await?;
        Ok(bytes)
    }

    pub(crate) async fn request_bytes_with_headers<B>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<(Vec<u8>, reqwest::header::HeaderMap), CliError>
    where
        B: Serialize + ?Sized,
    {
        const BACKOFF_BASE_MS: u64 = 500;

        let url = self.request_url(path)?;
        let mut bearer = self.tokens.bearer().await?;
        let mut attempt = 0u32;
        let mut auth_refreshed = false;
        let max_attempts = crate::runtime_limits::max_attempts();
        let idempotent = method == Method::GET || method == Method::HEAD;

        loop {
            attempt += 1;
            let mut req = self
                .http
                .request(method.clone(), url.clone())
                .header("Authorization", format!("Bearer {bearer}"));
            if let Some(platform) = self.ci_platform {
                req = req.header("X-Deslicer-CI-Platform", platform.header_value());
            }
            req = self.apply_idempotency_header(req, &method, path);
            if let Some(payload) = body {
                req = req.json(payload);
            }

            let response = match req.send().await {
                Ok(response) => response,
                Err(err) if idempotent && attempt < max_attempts && is_connect_or_timeout(&err) => {
                    let delay =
                        retry_delay(&reqwest::header::HeaderMap::new(), attempt, BACKOFF_BASE_MS);
                    tokio::time::sleep(delay).await;
                    continue;
                }
                Err(err) => return Err(CliError::Transport(err.to_string())),
            };

            let status = response.status();

            // Short-lived CI OIDC JWTs can expire mid-command: refresh once
            // and retry before surfacing the 401.
            if status == reqwest::StatusCode::UNAUTHORIZED && !auth_refreshed {
                auth_refreshed = true;
                if let Some(fresh) = self.tokens.force_refresh().await? {
                    bearer = fresh;
                    continue;
                }
            }

            if idempotent && is_retryable_status(status) && attempt < max_attempts {
                let delay = retry_delay(response.headers(), attempt, BACKOFF_BASE_MS);
                tokio::time::sleep(delay).await;
                continue;
            }

            let retry_after = parse_retry_after_header(response.headers());
            let headers = response.headers().clone();
            let bytes = response
                .bytes()
                .await
                .map_err(|e| CliError::Transport(e.to_string()))?;

            if status.is_success() {
                crate::idempotency::note_replayed(crate::idempotency::response_indicates_replay(
                    &headers, &bytes,
                ));
                return Ok((bytes.to_vec(), headers));
            }

            let body_text = String::from_utf8_lossy(&bytes).into_owned();
            return Err(self.map_http_error(status, &body_text, retry_after, path));
        }
    }
}

fn is_connect_or_timeout(err: &reqwest::Error) -> bool {
    // Do not use `is_request()`: it also matches builder/invalid-URL style
    // failures that are not transient.
    err.is_connect() || err.is_timeout()
}

impl Client {
    fn apply_idempotency_header(
        &self,
        req: reqwest::RequestBuilder,
        method: &Method,
        path: &str,
    ) -> reqwest::RequestBuilder {
        match (&self.idempotency_key, method) {
            (Some(key), &Method::POST) if crate::idempotency::is_plan_create_path(path) => {
                req.header("Idempotency-Key", key.as_str())
            }
            _ => req,
        }
    }

    async fn request_status<B>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<(reqwest::StatusCode, String), CliError>
    where
        B: Serialize + ?Sized,
    {
        let url = self.request_url(path)?;
        let bearer = self.tokens.bearer().await?;
        let mut req = self
            .http
            .request(method.clone(), url)
            .header("Authorization", format!("Bearer {bearer}"));
        if let Some(platform) = self.ci_platform {
            req = req.header("X-Deslicer-CI-Platform", platform.header_value());
        }
        req = self.apply_idempotency_header(req, &method, path);
        if let Some(payload) = body {
            req = req.json(payload);
        }
        let response = req
            .send()
            .await
            .map_err(|e| CliError::Transport(e.to_string()))?;
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response
            .bytes()
            .await
            .map_err(|e| CliError::Transport(e.to_string()))?;
        if status.is_success() {
            crate::idempotency::note_replayed(crate::idempotency::response_indicates_replay(
                &headers, &bytes,
            ));
        }
        Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
    }

    fn request_url(&self, path: &str) -> Result<url::Url, CliError> {
        let mut url = crate::http::join_api_path(&self.base, path)?;
        crate::http::assert_url_allowed(&url)?;
        if let Some(env) = &self.environment {
            url.query_pairs_mut().append_pair("environment", env);
        }
        Ok(url)
    }
}

fn parse_change_plan_body(bytes: &[u8]) -> Result<ChangePlan, CliError> {
    if let Ok(envelope) = serde_json::from_slice::<types::ChangePlanResponse>(bytes) {
        if let Some(plan) = envelope.plan {
            return Ok(plan);
        }
    }
    serde_json::from_slice::<ChangePlan>(bytes)
        .map_err(|e| CliError::Transport(format!("invalid plan JSON: {e}")))
}

fn filter_plans(
    plans: &[ChangePlan],
    status: Option<&str>,
    since: Option<&str>,
    filter: Option<&str>,
) -> Vec<ChangePlan> {
    plans
        .iter()
        .filter(|plan| {
            if let Some(want) = status {
                if !plan.status.eq_ignore_ascii_case(want) {
                    return false;
                }
            }
            if !crate::list_filter::matches(
                filter,
                &[
                    Some(plan.external_id()),
                    Some(plan.status.as_str()),
                    plan.name.as_deref(),
                ],
            ) {
                return false;
            }
            if let Some(since) = since {
                let ts = plan
                    .updated_at
                    .as_deref()
                    .or(plan.created_at.as_deref())
                    .unwrap_or("");
                // RFC3339 / ISO-8601 timestamps compare lexicographically.
                if ts.is_empty() || ts < since {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[test]
    fn parses_wrapped_approve_response() {
        let body = br#"{"success":true,"message":"ok","plan":{"id":"row","plan_id":"ext","status":"approved_unsigned"}}"#;
        let plan = parse_change_plan_body(body).expect("plan");
        assert_eq!(plan.external_id(), "ext");
        assert_eq!(plan.status, "approved_unsigned");
    }

    #[test]
    fn request_url_preserves_proxy_prefix_without_trailing_slash() {
        let base = Url::parse("https://staging-api.deslicer.ai/api/cli/observer").expect("url");
        let client = Client::new(base, "tok".to_string());
        let url = client.request_url("api/v1/groups").expect("join");
        assert_eq!(
            url.as_str(),
            "https://staging-api.deslicer.ai/api/cli/observer/api/v1/groups"
        );
    }

    #[tokio::test]
    async fn filtered_list_stops_at_the_requested_page() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        let mut first = Vec::new();
        for n in 0..50 {
            first.push(serde_json::json!({
                "id": format!("row-{n}"),
                "plan_id": format!("00000000-0000-4000-8000-{n:012}"),
                "status": "completed"
            }));
        }
        Mock::given(method("GET"))
            .and(path("/api/v1/plans"))
            .and(query_param("limit", "50"))
            .and(query_param("offset", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(first))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/plans"))
            .and(query_param("limit", "50"))
            .and(query_param("offset", "50"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(vec![serde_json::json!({
                    "id": "row-pending",
                    "plan_id": "11111111-1111-4111-8111-111111111111",
                    "status": "pending_approval"
                })]),
            )
            .expect(1)
            .mount(&server)
            .await;

        let client = Client::new(Url::parse(&server.uri()).unwrap(), "tok".to_string());
        let page = client
            .list_plans_page(
                Some("pending_approval"),
                None,
                None,
                &crate::pagination::PageArgs {
                    limit: Some(1),
                    cursor: None,
                },
            )
            .await
            .expect("page");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].status, "pending_approval");
        assert!(page.total.is_none() || page.total == Some(1));
        assert!(!page.partial);
    }

    #[tokio::test]
    async fn filtered_list_cap_does_not_return_a_restart_cursor() {
        use wiremock::matchers::{method, path, query_param};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        let mut rows = Vec::new();
        for n in 0..50 {
            rows.push(serde_json::json!({
                "id": format!("row-{n}"),
                "plan_id": format!("00000000-0000-4000-8000-{n:012}"),
                "status": "completed"
            }));
        }
        Mock::given(method("GET"))
            .and(path("/api/v1/plans"))
            .and(query_param("limit", "50"))
            .and(query_param("offset", "0"))
            .respond_with(ResponseTemplate::new(200).set_body_json(rows))
            .expect(1)
            .mount(&server)
            .await;

        let client = Client::new(Url::parse(&server.uri()).unwrap(), "tok".to_string());
        let page = client
            .fetch_filtered_plans_page(
                Some("pending_approval"),
                None,
                None,
                &crate::pagination::PageArgs {
                    limit: Some(1),
                    cursor: None,
                },
                1,
            )
            .await
            .expect("capped page");
        assert!(page.items.is_empty());
        assert!(page.partial);
        assert_eq!(page.next_cursor, None);
    }

    #[test]
    fn request_url_preserves_proxy_prefix_with_trailing_slash() {
        let base = Url::parse("https://staging-api.deslicer.ai/api/cli/observer/").expect("url");
        let client = Client::new(base, "tok".to_string());
        let url = client.request_url("api/v1/groups").expect("join");
        assert_eq!(
            url.as_str(),
            "https://staging-api.deslicer.ai/api/cli/observer/api/v1/groups"
        );
    }
}
