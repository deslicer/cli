# Certificates (`deslicer certificate`)

Device session required. These commands call `/api/cli/certificates`. They never issue certificates.

Reads:

```
deslicer certificate list --limit 50
deslicer certificate observed
deslicer certificate expiring
deslicer certificate show --id <certificate-id>
deslicer certificate deploy-preview --id <certificate-id>
```

`deploy-plan` creates a pending change plan from deploy hints. It does not approve or deploy:

```
deslicer certificate deploy-plan --id <certificate-id>
```

Without `--yes` the CLI prints a dry-run and sends nothing.
