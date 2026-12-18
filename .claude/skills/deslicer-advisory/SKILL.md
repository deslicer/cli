---
name: deslicer-advisory
description: Inspect security advisory exposure and draft gated remediations through the deslicer CLI. Use when the user asks for advisory summary, catalog, host exposure, remediation preview, or a mitigation draft. Requires a device session and advisory commands in deslicer schema. Writes stay dry-run unless --yes.
---

# Deslicer advisory

Follow [deslicer-cli](../deslicer-cli/SKILL.md) for JSON, exit codes, and auth. Advisory commands use a device session on `--deslicer-api-url`. A tools token is the wrong plane.

If `deslicer schema --command "advisory summary"` fails, stop. Released 1.9.1 has no `advisory`. Do not call `/api/cli/advisories` or `deslicer agent run` as a substitute.

## Loop

Always pass `-o json --no-input` and `--deslicer-api-url` from the device session. Discover flags with `deslicer schema --command`. Parse stdout as one pretty JSON document. Page `advisory list` and `advisory catalog` with `--limit` / `--offset`.

Reads:

```bash
deslicer -o json --no-input --deslicer-api-url URL advisory summary
deslicer -o json --no-input --deslicer-api-url URL advisory list --limit 50
deslicer -o json --no-input --deslicer-api-url URL advisory catalog --query openssl
deslicer -o json --no-input --deslicer-api-url URL advisory show --svd SVD-2024-001
deslicer -o json --no-input --deslicer-api-url URL advisory host --host 11111111-1111-4111-8111-111111111111
deslicer -o json --no-input --deslicer-api-url URL advisory remediate-preview --svd SVD-2024-001 --host 11111111-1111-4111-8111-111111111111
```

`advisory remediate-preview` is a read. Pass `--svd` and either `--host` or `--group`. Run it before `advisory remediate`. `remediate` needs `--package-sha256` and `--preview-token` from that preview.

Writes print a dry-run unless `--yes`. They never approve or deploy:

```bash
deslicer -o json --no-input advisory status --exposure 11111111-1111-4111-8111-111111111111 --status mitigated --reason "patched"
deslicer -o json --no-input advisory remediate --svd SVD-2024-001 --host 11111111-1111-4111-8111-111111111111 --package-sha256 <64 hex> --preview-token <64 hex>
deslicer -o json --no-input advisory mitigate --file mitigation.json
```

`--status` is `open`, `mitigated`, or `accepted_risk`. `mitigated` and `accepted_risk` need `--reason`. `accepted_risk` also needs a future `--expires-at`. Dry-run does not need a device session.

## Hard rules

- Do not pass `--yes` on `advisory status`, `advisory remediate`, or `advisory mitigate` unless the latest message names that action.
- Do not approve or deploy a drafted plan.
- Do not invent SVD ids, host UUIDs, preview tokens, or package digests.
- Exit 4 `auth.device_session_required` means a device session is required.
- Exit 15 means this portal has no `/api/cli/advisories` route. Do not log in again.
