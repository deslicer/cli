# Fleet (`deslicer fleet`)

Device session required. These commands call `/api/cli/fleet` on the portal that minted the session.

## Hosts

Paged host list with liveness and Splunk status badges plus storage sample time. Show and status read one host. SHC members use one batched observation list.

```
deslicer fleet hosts list --limit 50
deslicer fleet hosts show --host-id 11111111-1111-4111-8111-111111111111
deslicer fleet hosts status --host-id 11111111-1111-4111-8111-111111111111
deslicer fleet hosts shc --limit 50
```

`--host-id` is the Observer host UUID from `fleet hosts list`. Responses omit raw `host_facts` and credentials.

## Apps

Reads:

```
deslicer fleet apps list --limit 50
deslicer fleet apps registry list --query nix --limit 20
deslicer fleet apps git list
deslicer fleet apps git repos --installation 42
deslicer fleet apps updates
deslicer fleet apps drift
```

`inventory apps` still lists Observer insights apps. `fleet apps list` is the portal-backed page used by Fleet › Apps.

Install drafts a pending plan. It does not approve or deploy:

```
deslicer fleet apps install --group <inventory-group-uuid> --app Splunk_TA_nix \
  --artifact splunk-ta-nix --scope apps --version 8.0.0
```

Without `--yes` the CLI prints a dry-run and sends nothing. Pass `--yes` only when a human asked to create that plan.
