---
name: deslicer-fleet
description: Inspect Fleet hosts, apps, registry, Git sources, updates, and drift through the deslicer CLI. Use when the user asks to list fleet hosts or apps, search the App Registry, check app drift or pins, or draft a registry install. Requires a device session and fleet commands in deslicer schema. Install stays dry-run unless --yes.
---

# Deslicer Fleet

Follow [deslicer-cli](../deslicer-cli/SKILL.md) for JSON, exit codes, and auth. Fleet uses a device session on `--deslicer-api-url`. A tools token is the wrong plane. A logged-in `whoami` from `OBSERVER_API_URL` plus `DESLICER_API_TOKEN` is not enough.

If `deslicer schema --command "fleet hosts list"` fails, stop. Released 1.9.1 has no `fleet`. Do not call `/api/cli/fleet`, portal pages, or `deslicer agent run` as a substitute.

`inventory apps` lists Observer insights apps. `fleet apps list` is the portal Fleet › Apps page. `fleet hosts list` is the enrolled host page with status badges and storage sample time.

## Loop

Always pass `-o json --no-input` and `--deslicer-api-url` from the device session. Discover flags with `deslicer schema --command` for the path you are about to run. Parse stdout as one pretty JSON document. Page lists with `--limit` and `--offset`, not `--cursor`.

Reads (safe when the human asked to inspect):

```bash
deslicer -o json --no-input --deslicer-api-url URL fleet hosts list --limit 50
deslicer -o json --no-input --deslicer-api-url URL fleet hosts show --host-id 11111111-1111-4111-8111-111111111111
deslicer -o json --no-input --deslicer-api-url URL fleet hosts status --host-id 11111111-1111-4111-8111-111111111111
deslicer -o json --no-input --deslicer-api-url URL fleet hosts shc --limit 50
deslicer -o json --no-input --deslicer-api-url URL fleet apps list --limit 50
deslicer -o json --no-input --deslicer-api-url URL fleet apps registry list --query nix --limit 20
deslicer -o json --no-input --deslicer-api-url URL fleet apps git list
deslicer -o json --no-input --deslicer-api-url URL fleet apps git repos --installation 42
deslicer -o json --no-input --deslicer-api-url URL fleet apps updates
deslicer -o json --no-input --deslicer-api-url URL fleet apps drift
```

`--host-id` comes from `fleet hosts list`. `--installation` comes from `fleet apps git list`. Do not invent either.

Install drafts a pending plan. It does not approve or deploy. Without `--yes` the CLI prints a dry-run and sends nothing. That dry-run does not need a device session:

```bash
deslicer -o json --no-input fleet apps install \
  --group 11111111-1111-4111-8111-111111111111 --app Splunk_TA_nix \
  --artifact splunk-ta-nix --scope apps --version 8.0.0
```

`--scope` is `apps`, `deployment-apps`, `manager-apps`, or `shcluster/apps`. Placeholders stay placeholders.

## Hard rules

- Do not pass `--yes` on `fleet apps install` unless the latest message names that action.
- Do not approve or deploy the drafted plan.
- Exit 4 `auth.device_session_required` means a device session is required. Do not switch to a tools token.
- Exit 15 means this portal has no `/api/cli/fleet` route. Do not log in again.
