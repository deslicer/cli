# Installation

Install `deslicer` on developer machines or CI runners. The binary name is **`deslicer`**; the Rust package on crates.io is **`deslicer-cli`**.

## Homebrew

```bash
brew tap deslicer/tap
brew install deslicer
```

Formula source: [github.com/deslicer/homebrew-tap](https://github.com/deslicer/homebrew-tap).

## cargo install

Requires Rust 1.88+ (see `rust-toolchain.toml` in the repo):

```bash
cargo install deslicer-cli
```

Verify:

```bash
deslicer --version
```

## curl install

```bash
curl -fsSL https://raw.githubusercontent.com/deslicer/cli/main/scripts/install.sh | bash
```

The script detects your OS/arch, downloads the matching release archive from [GitHub Releases](https://github.com/deslicer/cli/releases), verifies the SHA-256 checksum, and installs `deslicer` to `/usr/local/bin`. Overrides:

| Variable | Effect |
|----------|--------|
| `DESLICER_INSTALL_DIR` | Install destination (default `/usr/local/bin`) |
| `DESLICER_VERSION` | Pin a specific tag, e.g. `v1.3.2` (default: latest stable) |

Re-running the script updates an existing installation in place. It will be mirrored at `https://get.deslicer.ai/cli/install.sh` once that host is live.

## From source

Use this when you need a commit that is on `main` but not in a GitHub Release yet (or to install a local checkout, including uncommitted fixes):

```bash
git clone https://github.com/deslicer/cli.git
cd cli
./scripts/install-from-source.sh
```

Without a clone, the same script clones `main` into a temp directory, builds, and installs:

```bash
curl -fsSL https://raw.githubusercontent.com/deslicer/cli/main/scripts/install-from-source.sh | bash
```

Requires Rust (rustup honors `rust-toolchain.toml`). Overrides:

| Variable | Effect |
|----------|--------|
| `DESLICER_INSTALL_DIR` | Install destination (default: directory of an existing `deslicer`, otherwise `~/.local/bin`) |
| `DESLICER_REF` | Git ref to clone when not already in the repo (default `main`) |

This overwrites an existing `deslicer` on `PATH` so you are not stuck on the last tagged release.

## Updating

Pick the channel you installed with:

```bash
deslicer update                 # self-update from GitHub Releases (Linux/macOS)
deslicer update --check         # report whether a newer release exists
brew upgrade deslicer           # Homebrew installs
cargo install deslicer-cli --force
./scripts/install-from-source.sh  # rebuild current main or this checkout
```

`deslicer update` downloads the release archive for your platform, verifies the SHA-256 sidecar, and atomically replaces the running binary. It never installs prereleases unless you pass `--version vX.Y.Z-rc.N` explicitly. On Windows, download the new `.zip` from the releases page instead — in-place replacement of a running `.exe` is blocked by the OS.

If the binary lives in a root-owned directory (e.g. `/usr/local/bin`), re-run the install script with `sudo` instead of `deslicer update`.

### `HTTP 302 Found` while updating

Current installs use the channels above and should track the latest release.
The v1.6.0 pin in this section is only the one-time bridge for binaries older
than v1.6.0, which cannot follow GitHub release redirects
([issue #110](https://github.com/deslicer/cli/issues/110)). After that bridge, <!-- pragma: allowlist secret -->
`--version` should report a current release.

CLI versions before v1.6.0 cannot follow GitHub release redirects. Upgrade once
with current Homebrew or the pinned v1.6.0 installer:

```bash
brew update && brew upgrade deslicer
# or
DESLICER_VERSION=v1.6.0 bash <(
  curl -fsSL https://raw.githubusercontent.com/deslicer/cli/v1.6.0/scripts/install.sh
)
```

Then verify that your shell resolves the upgraded binary:

```bash
type -a deslicer
deslicer --version       # v1.6.0 or newer
deslicer update --check
```

`--check` only checks release metadata; it does not exercise archive redirects.
For a self-managed binary, run `deslicer update` and then `deslicer --version`
to verify the complete download, checksum, and replacement path. Keep Homebrew
installs on `brew upgrade deslicer`.

Release-path validation on macOS arm64: the published v1.6.0 binary successfully
ran `deslicer update --version v1.7.0`, reported `checksum verified`, and then
reported v1.7.0 from `--version`. This was tested with a temporary binary, not
the installed CLI. It covers the post-fix Darwin redirect path from
[issue #110](https://github.com/deslicer/cli/issues/110); pre-v1.6.0 binaries
still need the one-time recovery above.

## Docker

```bash
docker run --rm -it \
  -e OBSERVER_API_URL="${OBSERVER_API_URL}" \
  -e DESLICER_API_TOKEN="${DESLICER_API_TOKEN}" \
  ghcr.io/deslicer/cli:latest deslicer auth status
```

For CI OIDC, mount the platform-specific variables described below instead.

---

## CI platform matrix

All platforms use OIDC audience **`https://api.deslicer.ai`**. After the runner exposes a token, run:

```bash
deslicer auth login --environment <name>
deslicer change <subcommand> ...
```

### GitHub Actions

```yaml
permissions:
  id-token: write
  contents: read

jobs:
  plan:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Install deslicer
        run: |
          curl -fsSL https://github.com/deslicer/cli/releases/download/v1.3.2/deslicer-x86_64-unknown-linux-musl.tar.gz \
            | tar -xz
          sudo install deslicer /usr/local/bin/deslicer

      - name: Authenticate
        run: deslicer auth login --environment production
        env:
          # Provided automatically when permissions.id-token: write is set:
          # ACTIONS_ID_TOKEN_REQUEST_URL
          # ACTIONS_ID_TOKEN_REQUEST_TOKEN
          # Set DESLICER_API_URL only for a non-SaaS portal. SaaS defaults to
          # https://deslicer.ai.

      - name: Plan change
        run: deslicer change plan --environment production
```

| Variable | Source |
|----------|--------|
| `ACTIONS_ID_TOKEN_REQUEST_URL` | GitHub Actions (automatic) |
| `ACTIONS_ID_TOKEN_REQUEST_TOKEN` | GitHub Actions (automatic) |
| `DESLICER_API_URL` | Optional override (default `https://deslicer.ai`) |

Set `--ci-platform github` only if auto-detection fails.

### GitLab CI

```yaml
plan:
  image: alpine:latest
  id_tokens:
    DESLICER_OIDC_TOKEN:
      aud: https://api.deslicer.ai
  script:
    - apk add --no-cache curl
    - curl -fsSL ... | tar -xz && install deslicer /usr/local/bin/deslicer
    - deslicer auth login --environment production
    - deslicer change plan --environment production
```

| Variable | Source |
|----------|--------|
| `DESLICER_OIDC_TOKEN` | GitLab `id_tokens:` block (audience `https://api.deslicer.ai`) |
| `CI_JOB_JWT` | Legacy fallback on older GitLab versions |

### Azure DevOps

```yaml
steps:
  - task: Bash@3
    inputs:
      targetType: inline
      script: |
        deslicer auth login --environment production
        deslicer change deploy --environment production
    env:
      SYSTEM_OIDCREQUESTURI: $(System.OidcRequestUri)
      SYSTEM_ACCESSTOKEN: $(System.AccessToken)
      # Set DESLICER_API_URL only for a non-SaaS portal. SaaS defaults to
      # https://deslicer.ai.
```

Enable **Allow scripts to access the OAuth token** on the job. Azure exposes OIDC via `SYSTEM_OIDCREQUESTURI` and `SYSTEM_ACCESSTOKEN`.

| Variable | Source |
|----------|--------|
| `SYSTEM_OIDCREQUESTURI` | Azure Pipelines OIDC endpoint |
| `SYSTEM_ACCESSTOKEN` | Job OAuth token |
| `DESLICER_API_URL` | Optional override |

Set `--ci-platform azure` if auto-detection fails.

### Bitbucket Pipelines

```yaml
pipelines:
  default:
    - step:
        oidc: true
        script:
          - curl -fsSL ... | tar -xz && install deslicer /usr/local/bin/deslicer
          - deslicer auth login --environment production
          - deslicer change plan --environment production
```

| Variable | Source |
|----------|--------|
| `BITBUCKET_STEP_OIDC_TOKEN` | Bitbucket (requires `oidc: true` on the step) |
| `DESLICER_API_URL` | Optional override |

Set `--ci-platform bitbucket` if auto-detection fails.

### Local development

For interactive laptop use, start device login:

```bash
deslicer auth login
deslicer auth whoami
```

For local automation, use direct Observer credentials:

```bash
export OBSERVER_API_URL="https://observer.example.com:8088"
export DESLICER_API_TOKEN="<tools-scope-api-key>"
deslicer auth status
```

`DESLICER_DEV_TOKEN` is retired. The CLI never transmits it; when it is the
only attempted credential, commands fail with migration guidance. Unset it and
use device login for a person or the direct Observer pair above for automation.
`deslicer auth logout` clears only the stored device session; credentials
supplied through environment variables are unchanged.

Use `--ci-platform local` to force local mode.

---

## Supported platforms

| Platform | Auto-detect | Manual override |
|----------|-------------|-----------------|
| GitHub Actions | Yes | `--ci-platform github` |
| GitLab CI | Yes | `--ci-platform gitlab` |
| Azure DevOps | Yes | `--ci-platform azure` |
| Bitbucket Pipelines | Yes | `--ci-platform bitbucket` |
| Local / other | Fallback | `--ci-platform local` |

Unsupported CI without a matching override exits with code **8**.
