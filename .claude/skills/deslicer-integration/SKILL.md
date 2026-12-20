---
name: deslicer-integration
description: List, show, validate, and manage tenant integrations through the deslicer CLI. Use when the user asks to list integrations, check that an integration works, list tools for an integration, enable or disable a connection, add an integration, or inspect GDI-required connections. Requires a device session. Writes stay dry-run unless --yes. Never accepts secrets.
---

# Deslicer integration

Follow [deslicer-cli](../deslicer-cli/SKILL.md) for JSON, exit codes, and auth. Integration commands use a device session on `--deslicer-api-url`. A tools token is the wrong plane. Exit 4 `auth.device_session_required` means this command needs a device session.

If `deslicer schema --command "integration list"` fails, stop. Released 1.9.1 has no `integration`. Do not call `/api/cli/integrations` as a substitute.

## Reads

Always pass `-o json --no-input`. Parse stdout as one pretty JSON document.

```bash
deslicer -o json --no-input integration list --limit 50
deslicer -o json --no-input integration show --id <config-uuid>
deslicer -o json --no-input integration tools --id <config-uuid>
deslicer -o json --no-input integration templates --query splunk
deslicer -o json --no-input integration validate --id <config-uuid>
deslicer -o json --no-input integration gdi
```

`gdi inspect` also reports GDI-required coverage. Use `integration gdi` when a GDI read is blocked on a missing connection.

## Writes

`integration enable`, `integration disable`, and `integration add` print a dry-run until `--yes`. Do not pass `--yes` unless the latest message names that action.

The CLI never accepts secrets, tokens, or OAuth codes. If add returns `requires_ui` and `ui_url`, hand that URL to the human and stop. List, enable, disable, validate, and tools stay in the CLI.

Never print secrets from command output.
