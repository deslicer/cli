#!/usr/bin/env bash
# Repeatable CLI route matrix. Records pass/fail per check.
# Live portal reads run when DESLICER_LIVE_ROUTE_MATRIX=1.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
export DESLICER_LIVE_ROUTE_MATRIX="${DESLICER_LIVE_ROUTE_MATRIX:-0}"
cargo test --test e2e_cli_routes -- --nocapture
report="$root/target/cli-route-matrix.json"
if [[ -f "$report" ]]; then
  python3 - "$report" <<'PY'
import json, sys
doc = json.load(open(sys.argv[1]))
print(f"route matrix pass={doc['pass']} fail={doc['fail']}")
for row in doc["results"]:
    mark = "PASS" if row["ok"] else "FAIL"
    print(f"{mark} {row['check']} {row['path']} {row['detail']}")
sys.exit(0 if doc["fail"] == 0 else 1)
PY
fi
