# Security advisories (`deslicer advisory`)

Device session required. These commands call `/api/cli/advisories`.

Reads:

```
deslicer advisory summary
deslicer advisory list --limit 50
deslicer advisory catalog --query openssl
deslicer advisory show --svd SVD-2024-0001
deslicer advisory host --host <host-uuid>
deslicer advisory remediate-preview --svd SVD-2024-0001 --host <host-uuid>
```

Writes print a dry-run unless `--yes`. They never approve or deploy:

```
deslicer advisory status --exposure <uuid> --status mitigated --reason "patched"
deslicer advisory remediate --svd SVD-2024-0001 --host <host-uuid> \
  --package-sha256 <64 hex> --preview-token <64 hex>
deslicer advisory mitigate --file mitigation.json
```

Run `remediate-preview` first. `remediate` needs the preview digest and token.
