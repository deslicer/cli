# Deslicer CLI command index

Generated from `deslicer schema` (174 commands, schema_version 1). Required arguments and summaries come from that document. `write` means the command changes tenant or local state. `--yes` is required only where the yes column says yes. A group row is not a command; pick a subcommand.

Schema corrections, applied in this index:

- `change reject` and `change verify` write. Older schema marked both `mutating: false`.
- `change validate` writes a report unless you pass `--report-only`.
- `change plan` creates a plan immediately. It does not take `--yes`.
- `change approve` and `change deploy` write and do not take `--yes`. Do not run them unless the human asked in this turn.

Ops column is a read-only probe of https://ops.deslicer.show with a device session. `exit 15` means that host has no route. Do not log in again. `not probed` means it was not called. Do not treat that as success or failure.

| Command | Kind | --yes | Required | Ops | Summary |
|---|---|---|---|---|---|
| `agent` | group | no | — | not probed | Talk to an agent (REPL by default; device session) |
| `agent list` | read | no | — | ok | List the agents this session can run |
| `agent ls` | read | no | — | not probed | List recent runs started by this session |
| `agent clone` | write | yes | id | not probed | Clone an agent (and optional --bulk ids); dry-run unless --yes |
| `agent run` | write | no | — | not probed | Run an agent and stream its answer |
| `agent logs` | read | no | — | not probed | Read the output of a run that is already going |
| `agent resume` | read | no | — | not probed | Continue this session's last conversation |
| `agent repl` | read | no | — | not probed | Start a conversation. `deslicer agent` with no subcommand does this |
| `auth` | group | no | — | not probed | Sign in, check CI identity, and manage stored credentials |
| `auth login` | write | no | — | not probed | Exchange CI OIDC or start device login and store credentials for later commands |
| `auth logout` | write | no | — | not probed | Clear the stored device session (environment tokens are unchanged) |
| `auth status` | read | no | — | ok | Print CI platform, OIDC availability, and environment binding diagnostics |
| `auth whoami` | read | no | — | ok | Print the current CLI identity without dumping tokens |
| `change` | group | no | — | not probed | Create, inspect, approve, and deploy configuration change plans |
| `change plan` | write | no | — | exit 7 on a device session without --source-dir | Create a change plan from the current repo commit (or a local bundle) |
| `change list` | read | no | — | ok | List plans (filters + pagination) so agents can rediscover plan ids |
| `change show` | read | no | — | ok | Show one plan or list recent plans for an environment |
| `change approve` | write | no | --plan-id | not probed | Approve a plan pending human review (CI proxy attests the approver) |
| `change reject` | write | no | --plan-id | not probed | Reject a plan with an optional reason |
| `change deploy` | write | no | --plan-id | not probed | Queue and monitor rollout of an approved plan |
| `change revert` | write | yes | --plan-id | not probed | Create a Pending inverse plan from a completed plan (never auto-approves) |
| `change jobs` | read | no | --plan-id | exit 15 | List per-job state and retry_count for a plan's latest execution |
| `change retry` | write | yes | --plan-id | not probed | Retry failed plan jobs (dry-run unless --yes) |
| `change validate` | read with --report-only | no | --plan-id | ok with --report-only | Run or inspect validation for an existing persisted plan |
| `change verify` | write | no | --plan-id | not probed | Re-run compile verification and refresh the dry-run diff for a plan |
| `change status` | read | no | --plan-id | ok | Report plan lifecycle status and rollout progress (for CI wait steps) |
| `change upgrade` | group | no | — | not probed | Create a Pending rolling upgrade plan (never approves or deploys) |
| `change upgrade plan` | write | no | --family, --target, --to-version | not probed | Create a Pending rolling upgrade plan (never approves or deploys) |
| `change catalog` | group | no | — | not probed | Create Pending plan(s) from a catalog blueprint (dry-run unless --yes) |
| `change catalog plan` | write | yes | --target, id | not probed | Create Pending plan(s) from a blueprint (dry-run unless --yes) |
| `change remediate` | group | no | — | not probed | Create a draft remediation plan (dry-run unless --yes) |
| `change remediate draft` | write | yes | --app | not probed | Create a draft remediation plan (dry-run unless --yes) |
| `change app` | group | no | — | not probed | Adopt a live app (dry-run unless --yes) |
| `change app adopt` | write | yes | --host, app | not probed | Adopt a live app as Git-managed (dry-run unless --yes) |
| `change mapping` | group | no | — | not probed | Write an environment app mapping (dry-run unless --yes) |
| `change mapping set` | write | yes | --environment, --app, --source-path, --group | not probed | Upsert one environment app mapping (dry-run unless --yes) |
| `change mapping adopt` | write | yes | --environment, --app, --group | not probed | Adopt an app into the environment mapping (dry-run unless --yes) |
| `cloud` | group | no | — | not probed | Splunk Cloud stacks, credentials, and observe (read-only) |
| `cloud stack` | group | no | — | not probed | List, credential, or observe one Splunk Cloud stack |
| `cloud stack list` | read | no | — | exit 15 | List Splunk Cloud stacks that have a stored credential |
| `cloud stack credential` | group | no | — | not probed | List, test, or set the credential for one stack |
| `cloud stack credential list` | read | no | — | exit 15 | List ACS stack credentials (metadata only; tokens are never shown) |
| `cloud stack credential test` | read | no | --name | not probed | Test that the stored credential for a stack can reach ACS (read-only observe) |
| `cloud stack credential set` | write | yes | stack | not probed | Store or rotate the ACS JWT for a stack (dry-run unless --yes) |
| `cloud stack observe` | read | no | stack | not probed | Observe a stack (read-only scan; never applies) |
| `routine` | group | no | — | not probed | DAI routines (list, enable/disable, run, runs, report) |
| `routine list` | read | no | — | exit 15 | List DAI routines for this tenant |
| `routine enable` | write | yes | id | not probed | Enable a routine (dry-run unless --yes) |
| `routine disable` | write | yes | id | not probed | Disable a routine (dry-run unless --yes) |
| `routine run` | write | yes | id | not probed | Trigger a routine run (dry-run unless --yes); optional --model override |
| `routine runs` | read | no | id | not probed | List recent runs for a routine |
| `routine report` | read | no | run_id | not probed | Show a routine run report |
| `skill` | group | no | — | not probed | Skills marketplace (list, import) |
| `skill list` | read | no | — | exit 15 | List installed / marketplace skills (size, rename, scan results) |
| `skill import` | write | yes | source | not probed | Import a skill from a path or marketplace id (dry-run unless --yes) |
| `catalog` | group | no | — | not probed | Catalog blueprints (list, show, multi-target plan) |
| `catalog list` | read | no | — | exit 15 | List catalog blueprints |
| `catalog show` | read | no | id | not probed | Show one catalog blueprint |
| `catalog plan` | write | yes | --target, id | not probed | Create Pending plan(s) from a blueprint for --targets (dry-run unless --yes) |
| `remediate` | group | no | — | not probed | Remediate analyse / draft (draft plan id) |
| `remediate analyse` | read | no | — | exit 15 | Analyse remediation candidates (read-only) |
| `remediate draft` | write | yes | --app | not probed | Create a draft remediation plan id (dry-run unless --yes) |
| `license` | group | no | — | not probed | Tenant license status and bind |
| `license status` | read | no | — | exit 15 | Show tenant license status |
| `license bind` | write | yes | --key | not probed | Bind a license key (dry-run unless --yes) |
| `model` | group | no | — | not probed | Model catalogue and BYOK |
| `model list` | read | no | — | exit 15 | List available models for this tenant |
| `model byok` | group | no | — | not probed | Bring-your-own-key status / set |
| `model byok status` | read | no | — | exit 15 | Show BYOK configuration status |
| `model byok set` | write | yes | --provider, --key | not probed | Set a BYOK provider key (dry-run unless --yes) |
| `billing` | group | no | — | not probed | Billing usage and credits (read-only) |
| `billing usage` | read | no | — | exit 15 | Show usage for the current billing period |
| `billing credits` | read | no | — | exit 15 | Show credit balance |
| `org` | group | no | — | not probed | Org roles, teams, switch, and plan settings |
| `org roles` | read | no | — | exit 15 | List roles for the current org/tenant |
| `org teams` | read | no | — | exit 15 | List teams for the current org/tenant |
| `org switch` | write | yes | tenant | not probed | Switch the active tenant/org (dry-run unless --yes) |
| `org settings` | group | no | — | not probed | Plan approval / execution settings |
| `org settings approval` | write | yes | — | not probed | Show or update plan approval settings |
| `org settings execution` | write | yes | — | not probed | Show or update plan execution settings |
| `group` | group | no | — | not probed | List host groups (`id` or exact `name` for `change plan --target-group`) |
| `group list` | read | no | — | ok | List host groups (`id` or exact `name` for `change plan --target-group`) |
| `inventory` | group | no | — | not probed | List Ansible inventory groups, sync, or validate tenant environment YAML |
| `inventory list` | read | no | — | ok | List Ansible inventory groups and their hosts |
| `inventory apps` | group | no | — | exit 15 | List discovered apps (`--host` / `--group`); `apps adopt` to adopt |
| `inventory apps adopt` | write | yes | --host, app | not probed | Adopt a live app as Git-managed for one host (dry-run unless --yes) |
| `inventory sync` | write | no | — | not probed | Refresh `.deslicer/environments/<tenant-slug>.yml` from Observer host groups |
| `inventory validate` | read | no | — | exit 2 if the env file is missing | Validate `.deslicer/environments/<stem>.yml` (shape + live host groups) |
| `inventory import-seed` | write | no | --file | not probed | Declare hosts from a lab Ansible inventory seed YAML |
| `environment` | group | no | — | not probed | Build CI helpers from the tenant environments directory |
| `environment plan-matrix` | read | no | — | ok | Build a CI matrix from environment destinations that contain apps |
| `environment mapping` | group | no | — | not probed | Environment app mappings (Observer source of truth) |
| `environment mapping list` | read | no | --environment | not probed | List environment app mappings (Observer source of truth) |
| `environment mapping set` | write | yes | --environment, --app, --source-path, --group | not probed | Set / upsert one app mapping (dry-run unless --yes) |
| `environment mapping adopt` | write | yes | --environment, --app, --group | not probed | Adopt an app already on a host group into the mapping (dry-run unless --yes) |
| `init` | write | no | — | not probed | Write CI templates for a config repo (optional --bind) |
| `docs` | read | no | — | ok | Print documentation topic URLs (`--open` for a browser) |
| `enroll` | group | no | — | not probed | Mint, list, or revoke enrollment tokens (device session) |
| `enroll create` | write | no | --purpose | not probed | Mint a one-time enrollment token (shown once) |
| `enroll list` | read | no | — | ok | List enrollment tokens (never reprints the secret) |
| `enroll revoke` | write | no | --jti | not probed | Revoke a token by UUID jti |
| `worker` | group | no | — | not probed | Print worker install recipes (device session) |
| `worker instructions` | read | no | — | ok | Print a worker install recipe from the portal (no SSH) |
| `repo` | group | no | — | not probed | Provision or refresh a GitHub App config repo (device session) |
| `repo bootstrap` | write | yes | --installation | not probed | Create a private org repo via the GitHub App (dry-run unless --yes) |
| `repo refresh` | write | no | --installation, --repo-id | not probed | Open a workflow refresh pull request for one repo |
| `repo status` | read | no | --installation | not probed | List linked repos and bootstrap job fields |
| `repo auth` | read | no | — | ok | Print how bootstrap authenticates to GitHub (no network, no secrets) |
| `completion` | read | no | shell | not probed | Generate shell completions (bash, zsh, fish) |
| `update` | write | no | — | not probed | Update the deslicer binary to the latest release |
| `upgrade` | group | no | — | not probed | Splunk package upgrade intent (plan / flapping-gate status) |
| `upgrade readiness` | read | no | --target | not probed | Read-only upgrade readiness for one host (path, pin, captain stability) |
| `upgrade preview` | read | no | --family, --target, --to-version | not probed | Read-only rolling upgrade wave preview (no plan is created) |
| `upgrade plan` | write | no | --family, --target, --to-version | not probed | Create a Pending rolling upgrade plan (never approves or deploys) |
| `doctor` | read | no | — | ok | Readiness: API URL drift, local workflows, optional GitHub App check |
| `schema` | read | no | — | not probed | Emit machine-readable command / flag / exit-code schema (JSON) |
| `app-state` | group | no | — | not probed | Fingerprint a Splunk app directory and store immutable local objects |
| `app-state fingerprint` | read | no | --dir | not probed | Hash an app directory. Does not write |
| `app-state publish` | write | yes | --dir, --store | not probed | Store immutable objects for an app directory (dry-run unless --yes) |
| `app-state fetch` | write | yes | --store, --digest | not probed | Read one object back by digest (dry-run unless --yes and --output) |
| `gdi` | group | no | — | not probed | Durable GDI file onboarding (device session) |
| `gdi inspect` | read | no | — | not probed | Show required intake fields, follow-up actions, and whether the local pilot is advertised |
| `gdi list` | read | no | — | not probed | List this session's GDI intake runs so agents can rediscover run ids |
| `gdi start` | write | no | --environment, --index, --sourcetype, --path, --server-class, --parser, --revision | not probed | Start or attach to a durable file-onboarding intake |
| `gdi status` | read | no | --run-id | not probed | Read one intake run, generation, and receipts |
| `gdi resume` | write | no | --run-id, --client | not probed | Attach client IDs to a waiting intake, or recover an interrupted run |
| `gdi discover` | write | no | --run-id, --query | not probed | Look up a public add-on for a ready intake (stores one decision per generation) |
| `gdi rehearse` | write | no | --run-id | not probed | Run the labeled synthetic login rehearsal for a ready intake |
| `gdi pilot` | group | no | — | not probed | Local synthetic pilot worker |
| `gdi pilot start` | write | no | --run-id | not probed | Start or attach to the local synthetic pilot for a ready two-client intake |
| `gdi pilot status` | read | no | --run-id | not probed | Read the local synthetic pilot status and review path |
| `fleet` | group | no | — | not probed | Fleet apps, hosts, registry, Git sources, updates, and drift (device session) |
| `fleet apps` | group | no | — | not probed | Fleet Splunk apps |
| `fleet apps list` | read | no | — | not probed | List observed fleet apps |
| `fleet apps registry` | group | no | — | not probed | Search the App Registry catalog |
| `fleet apps registry list` | read | no | — | not probed | Search registry apps |
| `fleet apps git` | group | no | — | not probed | List GitHub app sources |
| `fleet apps git list` | read | no | — | not probed | List GitHub installations linked to this tenant |
| `fleet apps git repos` | read | no | --installation | not probed | List repositories for one GitHub installation |
| `fleet apps updates` | read | no | — | not probed | List registry-bound apps and pins |
| `fleet apps drift` | read | no | — | not probed | List app drift findings |
| `fleet apps install` | write | yes | --group, --app, --artifact, --scope, --version | not probed | Draft a registry install plan (dry-run unless --yes). Never approves or deploys. |
| `fleet hosts` | group | no | — | not probed | Enrolled fleet hosts, status badges, storage samples, and SHC members |
| `fleet hosts list` | read | no | — | not probed | List enrolled fleet hosts with status badges and storage sample time |
| `fleet hosts show` | read | no | --host-id | not probed | Show one fleet host, including storage sample time |
| `fleet hosts status` | read | no | --host-id | not probed | Read one host operational status |
| `fleet hosts shc` | read | no | — | not probed | List SHC members and captain observations |
| `advisory` | group | no | — | not probed | Security advisories: catalog, exposures, and gated drafts (device session) |
| `advisory summary` | read | no | — | not probed | Advisory exposure summary |
| `advisory list` | read | no | — | not probed | List advisory exposures |
| `advisory catalog` | read | no | — | not probed | Browse the advisory catalog |
| `advisory show` | read | no | --svd | not probed | Show one advisory |
| `advisory host` | read | no | --host | not probed | List advisories for one host |
| `advisory status` | write | yes | --exposure, --status | not probed | Update one exposure status (dry-run unless --yes) |
| `advisory remediate-preview` | read | no | --svd | not probed | Preview an advisory remediation target (read-only) |
| `advisory remediate` | write | yes | --svd, --package-sha256, --preview-token | not probed | Draft an advisory remediation plan (dry-run unless --yes). Never deploys. |
| `advisory mitigate` | write | yes | --file | not probed | Draft an advisory mitigation plan from a JSON file (dry-run unless --yes) |
| `certificate` | group | no | — | not probed | Certificate inventory and deploy-plan drafts (device session) |
| `certificate list` | read | no | — | not probed | List managed lifecycle certificates |
| `certificate observed` | read | no | — | not probed | List observed PEM certificates |
| `certificate expiring` | read | no | — | not probed | List expiring certificates |
| `certificate show` | read | no | --id | not probed | Show one managed certificate |
| `certificate deploy-preview` | read | no | --id | not probed | Preview certificate deploy-plan change items (read-only) |
| `certificate deploy-plan` | write | yes | --id | not probed | Draft a certificate deploy plan (dry-run unless --yes). Never deploys. |
| `integration` | group | no | — | not probed | Tenant integrations: list, validate, tools, and gated enable/disable/add (device session) |
| `integration list` | read | no | — | not probed | List configured integrations |
| `integration show` | read | no | --id | not probed | Show one integration |
| `integration tools` | read | no | --id | not probed | List cached tools for one integration |
| `integration templates` | read | no | — | not probed | List available integration templates |
| `integration validate` | read | no | --id | not probed | Check that a saved integration can connect |
| `integration gdi` | read | no | — | not probed | Show GDI-required integration coverage |
| `integration enable` | write | yes | --id | not probed | Enable an integration (dry-run unless --yes) |
| `integration disable` | write | yes | --id | not probed | Disable an integration (dry-run unless --yes) |
| `integration add` | write | yes | --template | not probed | Add an integration (dry-run unless --yes). Secret and OAuth setup stay in the UI. |
