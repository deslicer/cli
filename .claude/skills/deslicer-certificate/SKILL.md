---
name: deslicer-certificate
description: Inspect certificate inventory and preview deploy plans through the deslicer CLI. Use when the user asks to list managed, observed, or expiring certificates, show one certificate, or preview a deploy plan. Requires a device session and certificate commands in deslicer schema. Never issues certificates. deploy-plan stays dry-run unless --yes.
---

# Deslicer certificate

Follow [deslicer-cli](../deslicer-cli/SKILL.md) for JSON, exit codes, and auth. Certificate commands use a device session on `--deslicer-api-url`. A tools token is the wrong plane. These commands never issue certificates.

If `deslicer schema --command "certificate list"` fails, stop. Released 1.9.1 has no `certificate`. Do not call `/api/cli/certificates` or `deslicer agent run` as a substitute.

## Loop

Always pass `-o json --no-input` and `--deslicer-api-url` from the device session. Discover flags with `deslicer schema --command`. Parse stdout as one pretty JSON document. Page lists with `--limit` and `--offset`.

Reads:

```bash
deslicer -o json --no-input --deslicer-api-url URL certificate list --limit 50
deslicer -o json --no-input --deslicer-api-url URL certificate observed
deslicer -o json --no-input --deslicer-api-url URL certificate expiring
deslicer -o json --no-input --deslicer-api-url URL certificate show --id 11111111-1111-4111-8111-111111111111
deslicer -o json --no-input --deslicer-api-url URL certificate deploy-preview --id 11111111-1111-4111-8111-111111111111
```

Take `--id` from `certificate list` or `certificate show`. Do not invent it. Run `deploy-preview` before any deploy-plan draft.

`deploy-plan` creates a pending change plan from deploy hints. It does not approve, issue, or deploy. Without `--yes` the CLI prints a dry-run and sends nothing. That dry-run does not need a device session:

```bash
deslicer -o json --no-input certificate deploy-plan --id 11111111-1111-4111-8111-111111111111
```

## Hard rules

- Do not pass `--yes` on `certificate deploy-plan` unless the latest message names that action.
- Do not issue, renew, approve, or deploy certificates.
- Exit 4 `auth.device_session_required` means a device session is required.
- Exit 15 means this portal has no `/api/cli/certificates` route. Do not log in again.
