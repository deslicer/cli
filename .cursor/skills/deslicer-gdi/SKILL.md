---
name: deslicer-gdi
description: Inspect, start, resume, and read durable Splunk UF file-onboarding runs through the deslicer CLI. Use when the user asks to onboard a file source, ingest or monitor a UF or universal-forwarder log file, start guided data ingestion, check a GDI run, attach clients, look up a public add-on, or run a labeled synthetic rehearsal or pilot. Requires a device session and gdi commands in deslicer schema. Never approves, deploys, or passes samples or credentials.
---

# Deslicer GDI

Follow [deslicer-cli](../deslicer-cli/SKILL.md) for JSON, exit codes, and auth. GDI uses a device session on `--deslicer-api-url`. A tools token is the wrong plane. A logged-in `whoami` from `OBSERVER_API_URL` plus `DESLICER_API_TOKEN` is not enough.

If `deslicer schema` has no `gdi` commands, stop. The installed binary cannot run GDI. Released 1.9.1 has no `gdi`. Do not call `/api/cli/gdi`, portal chat tools, or `deslicer agent run` as a substitute.

## Loop

Always pass `-o json --no-input` and `--deslicer-api-url` from the device session. Discover flags with `deslicer schema --command` for the path you are about to run (`gdi start`, `gdi list`, `gdi resume`, `gdi discover`, `gdi rehearse`, `gdi pilot start`). Parse GDI stdout as one pretty JSON document. Exit 4 `auth.device_session_required` means this command needs a device session, not a tools token.

1. `deslicer -o json --no-input gdi inspect`
2. If inspect reports missing GDI integrations, run `deslicer -o json --no-input integration gdi` or `integration list`. Do not enable or add unless the latest message names that action. See [deslicer-integration](../deslicer-integration/SKILL.md).
3. Ask the human for any missing dataset field. Do not infer sourcetype, index, parser, or clients from a filename.
4. Start only when the human asked to start intake, and only with the seven metadata flags:

```bash
deslicer -o json --no-input gdi start \
  --environment lab --index pilot --sourcetype lab:login \
  --path /var/log/login.log --server-class linux-canary \
  --parser indexer --revision 1
```

`--parser` is `indexer` or `heavy-forwarder` (`heavy_forwarder` is accepted). Omit `--client` when IDs are unknown; the run waits in `waiting_clients`. A new target set needs a new `--revision`. Placeholders stay placeholders. Never copy `lab` or `uf-a` onto a real tenant.

5. Read with `deslicer -o json --no-input gdi status --run-id "$RUN_ID"`. After a timeout, `deslicer -o json --no-input gdi list --limit 20` before starting again. Page with `--cursor` from `next_cursor`. The same dataset attaches.
6. Resume only with client IDs the human named, or with `clients` from `gdi list` for that run: `deslicer -o json --no-input gdi resume --run-id "$RUN_ID" --client <id>`.
7. `ready_for_discovery` means intake only. `mayDeploy` is false.
8. `gdi discover --run-id "$RUN_ID" --query <term>` needs an explicit request. Keep `--allow-splunkbase` off unless the human separately allowed public Splunkbase. Pass `--pin-artifact` and `--pin-version` together.
9. `gdi rehearse --run-id "$RUN_ID"` and `gdi pilot start --run-id "$RUN_ID"` are synthetic. Optional `--scenario` and `--max-lag` come from schema. Label every result synthetic. If `gdi pilot status` returns `reviewPath` or `awaiting_approval`, hand that to the owner and stop.

## Hard rules

- Do not run `gdi start`, `gdi resume`, `gdi discover`, `gdi rehearse`, or `gdi pilot start` unless the latest message names that action.
- Do not approve, decline, or open `reviewPath`.
- Do not pass event samples, credentials, tokens, or customer log text.
- Do not treat rehearsal output or `fixture.status` as live ingestion proof.
- Exit 15 means this portal has no GDI route. Do not log in again.
