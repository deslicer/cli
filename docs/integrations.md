# Integrations (`deslicer integration`)

Device session required. These commands call `/api/cli/integrations` on the portal that minted the session. A tools token is the wrong plane.

Reads:

```
deslicer integration list --limit 50
deslicer integration show --id <config-uuid>
deslicer integration tools --id <config-uuid>
deslicer integration templates --query splunk
deslicer integration validate --id <config-uuid>
deslicer integration gdi
```

`gdi inspect` also reports GDI-required integration coverage. Use `integration gdi` or `integration list` when a GDI read is blocked on a missing connection.

Writes stay dry-run unless `--yes`:

```
deslicer integration enable --id <config-uuid>
deslicer integration disable --id <config-uuid>
deslicer integration add --template deslicer-registry-splunkbase --name "App Registry"
```

Without `--yes` the CLI prints a dry-run and sends nothing. Pass `--yes` only when a human asked for that write.

The CLI never accepts secrets, tokens, or OAuth codes. Templates that need those print a portal `ui_url` so the signed-in owner can finish setup in the UI. List, enable, disable, validate, and tools stay in the CLI.

Responses omit passwords, tokens, and encrypted config. `validate` returns health status and tool names only.
