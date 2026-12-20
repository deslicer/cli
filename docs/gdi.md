# GDI file onboarding

`deslicer gdi` drives the durable Universal Forwarder file-onboarding workflow on deslicer-ai. It uses the device session, the same plane as `deslicer agent` and `deslicer routine`. A tools token is the wrong plane.

The CLI does not prompt. Pass flags, read JSON, and stop for the signed-in owner when a review path appears. Intake never deploys, installs an add-on, or verifies live ingestion.

## Loop

1. `deslicer -o json --no-input gdi inspect`
2. If inspect reports missing GDI integrations, run `deslicer integration gdi` or `deslicer integration list`. Enable or add only after a human asks. See [integrations.md](integrations.md).
3. Collect missing dataset fields from the human. Do not infer sourcetype, index, parser, or client IDs from a filename.
4. Start only with explicit metadata:

```bash
deslicer -o json --no-input gdi start \
  --environment lab --index pilot --sourcetype lab:login \
  --path /var/log/login.log --server-class linux-canary \
  --parser indexer --revision 1
```

The same normalized dataset attaches to the existing run. A new target set needs a new `--revision`. Omit `--client` when the IDs are unknown; the run waits in `waiting_clients`.

5. Read with `gdi status --run-id`. `ready_for_discovery` means intake only.
6. Resume with explicit `--client` values. Never invent them.
7. `gdi discover` is a networked lookup. Default `--allow-splunkbase` is false. Public fallback needs a separate human yes.
8. `gdi rehearse` and `gdi pilot start` are synthetic. Label every result synthetic. `gdi pilot status` may return `reviewPath`. Only the signed-in owner decides in the portal.

`gdi list` rediscovers run ids after a timeout. Default page size is 20, max 100. When another page exists, JSON includes `next_cursor` and human output prints the same cursor plus `deslicer gdi list --cursor …`.

## Exit 15

Exit 15 means this portal has no `/api/cli/gdi` route. Do not log in again. Upgrade the portal or point `--deslicer-api-url` at a host that ships the GDI CLI API.

## What the CLI will not do

- Approve or decline a pilot
- Pass event samples, credentials, or query text from customer logs
- Treat rehearsal or `fixture.status` as live evidence
- Use `deslicer agent run` as a substitute for these commands
