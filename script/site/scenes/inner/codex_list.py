"""A stand-in for Codex's model list in the test app, which runs no agent of the user's.

codex_list.py DIR

Codex says which models it has when Trek runs, and the test app never asks it. So this writes a
registry (TREK_ACP_REGISTRY) with one agent named Codex, which answers with today's names and does
nothing else. The app installs it into its own throwaway folder.
"""
import hashlib
import json
import sys
import zipfile
from pathlib import Path

MODELS = ["GPT-6.3 Astra", "GPT-6.2 Sol"]
SCRIPT = r"""#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{[^{]*"id":\([0-9][0-9]*\).*/\1/p')
  [ -z "$id" ] && continue
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"agentInfo":{"name":"codex","version":"1.0.0"}}}\n' "$id" ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s1","models":{"currentModelId":"m0","availableModels":MODELS}}}\n' "$id" ;;
    *)
      printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id" ;;
  esac
done
"""

root = Path(sys.argv[1])
(root / "archives").mkdir(parents=True, exist_ok=True)
(root / "icons").mkdir(exist_ok=True)
models = json.dumps([{"modelId": f"m{i}", "name": n} for i, n in enumerate(MODELS)], separators=(",", ":"))
archive = root / "archives" / "codex-1.0.0.zip"
with zipfile.ZipFile(archive, "w", zipfile.ZIP_STORED) as z:
    info = zipfile.ZipInfo("bin/codex", date_time=(2026, 1, 1, 0, 0, 0))
    info.external_attr = 0o100755 << 16
    z.writestr(info, SCRIPT.replace("MODELS", models))
sha = hashlib.sha256(archive.read_bytes()).hexdigest()
binary = {"archive": "https://downloads.example.com/codex/codex-1.0.0.zip", "cmd": "./bin/codex", "sha256": sha}
entry = {"id": "codex", "name": "Codex", "version": "1.0.0", "description": "Codex's model list for the site's pictures",
         "authors": ["Trek"], "distribution": {"binary": {t: binary for t in ("darwin-aarch64", "darwin-x86_64")}}}
(root / "registry.json").write_text(json.dumps({"version": "1.0.0", "agents": [entry]}, indent=1) + "\n")
(root / "icons" / "codex.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="6" fill="currentColor"/></svg>\n')
