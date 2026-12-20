# Changelog

User-facing notes for the CLI. Older releases are on the
[GitHub Releases](https://github.com/deslicer/cli/releases) page. <!-- pragma: allowlist secret -->
The published notes are generated from merged pull requests when the
tag is pushed; this file is the prepared copy.

## Unreleased

- `deslicer integration` lists, shows, validates, and lists tools for tenant
  integrations through `/api/cli/integrations`. Enable, disable, and add stay
  dry-run unless `--yes`. Secret and OAuth setup print a portal URL. See
  [docs/integrations.md](docs/integrations.md).
- `gdi inspect` reports GDI-required integration coverage and points at
  `deslicer integration list`.
- `deslicer fleet`, `deslicer advisory`, and `deslicer certificate` cover Fleet apps,
  security advisories, and certificate inventory through device-session `/api/cli/*`
  routes. Install, status, remediate, mitigate, and deploy-plan stay dry-run unless `--yes`.
- `deslicer gdi` drives durable Universal Forwarder file onboarding on deslicer-ai
  (`inspect`, `list`, `start`, `status`, `resume`, `discover`, `rehearse`,
  `pilot start`, `pilot status`). Device session required. See [docs/gdi.md](docs/gdi.md).
- `auth login --no-wait` stores the pending device code. A later `--wait` on the
  same `--deslicer-api-url` polls that code instead of starting a new one.
- `deslicer schema` publishes command examples and parser aliases. Human
  `gdi list` prints `next_cursor` when another page exists. GDI `access_denied`
  exits 4 instead of 1.
- `upgrade readiness`, `upgrade preview`, and `upgrade plan` send Observer
  `hosts.id` (the package-API row id) after resolving a hostname or agent
  `host_id`.

## 1.8.0 — Unreleased

Minor release with a **breaking default** for non-TTY stdout. Compare with
[v1.7.3...main](https://github.com/deslicer/cli/compare/v1.7.3...main). <!-- pragma: allowlist secret -->

### Breaking

- When stdout is **not a TTY** (GitHub Actions and every typical CI runner,
  pipes, agent captures), the CLI now defaults to **JSON for successful
  command stdout as well as errors** — not only stderr envelopes. This is
  keyed off TTY detection, not `CI=true`. TTY sessions still default to human
  text. Callers that need human logs in CI must pass `--output human` /
  `-o human` or set `DESLICER_OUTPUT=human`. In particular,
  `deslicer/change-action` runs `deslicer change <cmd>` with no format flag
  today, so its job logs will flip to JSON unless that action pins `--output`.
  ([#231](https://github.com/deslicer/cli/pull/231), <!-- pragma: allowlist secret -->
  fixes [#221](https://github.com/deslicer/cli/issues/221)) <!-- pragma: allowlist secret -->
- Every **success** JSON document now carries `"schema_version": 1`. Object
  payloads gain the field additively. Commands that previously printed a bare
  JSON **array** now wrap it as
  `{"schema_version":1,"items":[…]}` (scalars that are not objects become
  `{"schema_version":1,"value":…}`). Agents that assumed a top-level array
  must read `.items`. Human output is unchanged.
  ([#244](https://github.com/deslicer/cli/pull/244), <!-- pragma: allowlist secret -->
  fixes [#223](https://github.com/deslicer/cli/issues/223)) <!-- pragma: allowlist secret -->
- List command success JSON is now a **page object**
  `{schema_version, items, next_cursor, total?, partial}` instead of a bare
  array (`groups list`, `inventory apps`, `routine runs`) or the previous
  `enroll list` shape `{tokens, shown, total}`. Agents must read `.items`
  (enrollment tokens are under `.items`, not `.tokens`).
  ([#253](https://github.com/deslicer/cli/pull/253), <!-- pragma: allowlist secret -->
  fixes [#224](https://github.com/deslicer/cli/issues/224)) <!-- pragma: allowlist secret -->

### Features

- [Command reference](docs/commands.md) lists every clap command, including the
  surfaces added in #163–#181 (cloud/acs, routine, remediate, model, billing,
  inventory apps, environment mappings, agent clone, registry plans,
  `repo bootstrap --check`, org, skill, license, catalog, upgrade).
  `docs commands` opens it. The GitHub-token init spec now says `repo doctor`
  was not shipped. (fixes #185)
- Command names follow noun-verb, singular nouns (#187). Canonical paths are
  `cloud stack` (alias `acs`), `model` (alias `models`), `environment`
  (alias `environments`), and `group` (alias `groups`). Splunk-changing
  verbs also live under `change` (`change upgrade plan`, `change catalog plan`,
  `change remediate draft`, `change app adopt`, `change mapping set|adopt`);
  the previous paths remain and print a stderr deprecation warning for two
  minor versions. `deslicer doctor` reports API URL drift and local workflow <!-- pragma: allowlist secret -->
  readiness, and with `--installation` runs the same GitHub App checks as
  `repo bootstrap --check`. List commands accept `--filter`. `catalog plan`
  and `upgrade plan` take repeatable `--target` (`--targets a,b` still works).

- Global `--timeout` / `DESLICER_TIMEOUT` (per-request HTTP) and `--retries`
  / `DESLICER_RETRIES` (default 2; `0` disables) with jittered backoff for
  idempotent GETs/HEADs on 429/502/503/504 and connect/timeout errors,
  honouring `Retry-After`. POST/PUT/PATCH/DELETE no longer retry on 5xx/429
  (previously up to 3 attempts). `change status` keeps `--timeout-secs` for
  poll wait (distinct from global HTTP `--timeout`).
  (fixes [#226](https://github.com/deslicer/cli/issues/226)) <!-- pragma: allowlist secret -->
- Uniform `plan_id` / `status` / `next_command` / `next_commands` on change
  plan create/advance JSON (and human `next:`), including `upgrade plan`.
  Deprecated `next_steps` is kept as an alias of `next_commands` for one
  release (including `upgrade plan`) so existing consumers keep working.
  (fixes [#225](https://github.com/deslicer/cli/issues/225)) <!-- pragma: allowlist secret -->
- `--idempotency-key` / `DESLICER_IDEMPOTENCY_KEY` on `change plan`,
  `remediate draft`, `catalog plan`, and `upgrade plan`, sent as
  `Idempotency-Key` on the plan-create POST only. Defaults only when a CI
  run id is present (run id + attempt/job + input hash); never defaults
  from local inputs alone. Replays surface `"replayed": true` with exit 0.
  (fixes [#228](https://github.com/deslicer/cli/issues/228)) <!-- pragma: allowlist secret -->
- `change list` with `--status` / `--since` / `--environment` / `--limit` /
  `--cursor`, plus opt-in `--limit`/`--cursor` on `groups list`,
  `inventory apps`, `routine runs`, and `enroll list`. Without those flags the
  CLI returns the full list (auto-paginating Observer pages when needed).
  Observer plan list uses `limit`/`offset` and `X-Total-Count`; CLI `--cursor`
  is the offset. `--status`/`--since` are applied client-side (Observer list
  has no filter query params).
  (fixes [#224](https://github.com/deslicer/cli/issues/224)) <!-- pragma: allowlist secret -->
- Global `--no-input` / `--non-interactive` and `DESLICER_NO_INPUT` so agents
  never prompt or open a browser. Commands that would prompt exit **2** with
  `input.required`. `auth login` gains `--no-wait` / `--wait`; pending device
  login exits **4** with `auth.pending` (`retryable: true`).
  (fixes [#227](https://github.com/deslicer/cli/issues/227)) <!-- pragma: allowlist secret -->

- JSON error envelope v1 on the last stderr line (`schema_version`, `code`,
  `kind`, `message`, `hint`, `next_command`, `retryable`, `exit_code`,
  `details`), plus canonical `--output`/`-o` and `DESLICER_OUTPUT`.
  `--json` remains; `--log-format` is deprecated.
  ([#231](https://github.com/deslicer/cli/pull/231)) <!-- pragma: allowlist secret -->

## 1.7.1 — Unreleased

Patch release. Compare with
[v1.7.0...main](https://github.com/deslicer/cli/compare/v1.7.0...main). <!-- pragma: allowlist secret -->

### Fixes

- Creating a change plan on a git-backed tenant reports the git-backed mode
  conflict and points at GitHub App or OIDC setup, instead of an ambiguous
  binding error. Path A2 failures no longer suggest `--source-dir`. Bundle
  upload is preflighted against change-management settings, so a git-backed
  tenant fails before the upload.
  ([#135](https://github.com/deslicer/cli/pull/135), <!-- pragma: allowlist secret -->
  fixes [#134](https://github.com/deslicer/cli/issues/134)) <!-- pragma: allowlist secret -->
- `deslicer update` human output and the OIDC troubleshooting docs show the <!-- pragma: allowlist secret -->
  CLI name again. They had been printing a literal scrub placeholder.
  ([#127](https://github.com/deslicer/cli/pull/127), <!-- pragma: allowlist secret -->
  fixes [#126](https://github.com/deslicer/cli/issues/126)) <!-- pragma: allowlist secret -->
- `deslicer change status` returns immediately when a plan is already failed, <!-- pragma: allowlist secret -->
  compile-failed, rejected, or expired, and exits 14. `--timeout-secs`
  defaults to 60 seconds, with a clearer message while a rollout is still
  running. `auth` and `change` help now includes command descriptions, flag
  help, and workflow examples.
  ([#124](https://github.com/deslicer/cli/pull/124), <!-- pragma: allowlist secret -->
  fixes [#122](https://github.com/deslicer/cli/issues/122) and <!-- pragma: allowlist secret -->
  [#123](https://github.com/deslicer/cli/issues/123)) <!-- pragma: allowlist secret -->
- `deslicer change show` renders a human-readable plan. <!-- pragma: allowlist secret -->
  ([#118](https://github.com/deslicer/cli/pull/118)) <!-- pragma: allowlist secret -->

### Documentation

- Agent skills default to authentication path A2 and describe the GitHub OIDC
  handoff.
  ([#119](https://github.com/deslicer/cli/pull/119)) <!-- pragma: allowlist secret -->
- Repository setup skill, plus end-to-end authentication and onboarding docs.
  ([#118](https://github.com/deslicer/cli/pull/118)) <!-- pragma: allowlist secret -->
- Propose-and-inspect skill for creating or inspecting a change plan.
  ([#117](https://github.com/deslicer/cli/pull/117)) <!-- pragma: allowlist secret -->

### Maintenance

- TruffleHog GitHub Action bump.
  ([#116](https://github.com/deslicer/cli/pull/116)) <!-- pragma: allowlist secret -->
- `thiserror` 2.0.21 and `rand` 0.10.3.
  ([#115](https://github.com/deslicer/cli/pull/115)) <!-- pragma: allowlist secret -->
