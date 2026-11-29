#!/bin/bash
# The 29 Nov rerun for Trek 0.4.72, one thing at a time; every step waits for a 1-minute load
# under 5 and the load is logged around it. The competitors' numbers stand except apps that updated.
# usage: run_0472.sh <scratch> <results_dir>
#   scratch/bin holds trek-0472, trek-0471, perf_seed, perf_checkpoint, axprobe, appprobe, and
#   with-mcp/{trek,trek-mcp} (0.4.72 with its MCP helper beside it, for the token test).
set -u
S="$1"; R="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"; ROOT="$HERE/../.."; B="$S/bin"
quiet() { while [ "$(sysctl -n vm.loadavg | awk '{print ($2 < 5) ? 0 : 1}')" = 1 ]; do sleep 30; done; }
say() { echo "$1 $(date '+%H:%M:%S') load $(sysctl -n vm.loadavg) free $(df -g / | awk 'NR==2{print $4}') GB"; }
skip() { [ -n "${ONLY:-}" ] && ! echo ",$ONLY," | grep -q ",$1,"; }
mkdir -p "$S/perf-tools" "$S/logs"; cp "$B/perf_seed" "$B/perf_checkpoint" "$S/perf-tools/"
say start
if ! skip perf; then
  quiet; say "perf 0.4.72"
  (cd "$ROOT" && ./bin/agent-cli perf launch idle stream long --bin "$B/trek-0472" --tools "$S/perf-tools" --out "$R/trek-perf-0472.json" --json) > "$S/logs/perf-0472.log" 2>&1
  quiet; say "perf 0.4.71 (launch, idle)"
  (cd "$ROOT" && ./bin/agent-cli perf launch idle --bin "$B/trek-0471" --tools "$S/perf-tools" --out "$R/trek-perf-0471.json" --json) > "$S/logs/perf-0471.log" 2>&1
fi
if ! skip pairs; then
  say "stream pairs"
  PAIRS=4 python3 -I "$HERE/stream_pairs.py" "$R/stream-pairs.json" "$S/perf-tools" "0.4.71=$B/trek-0471" "0.4.72=$B/trek-0472" > "$S/logs/pairs.log" 2>&1
fi
if ! skip stress; then
  quiet; say "stress"
  THREADS=100,1000,5000,10000 SWARM=10,20,50 TABS=50,100,200 RUNS=3 SETTLE=25 IDLE_WAIT=660 \
    python3 -I "$HERE/trek_stress.py" "$B/trek-0472" "$B/perf_seed" "$R/trek-stress-0472.json" > "$S/logs/stress.log" 2>&1
fi
if ! skip real10; then
  quiet; say "real10"
  REST=120 LATENCY=1 python3 -I "$HERE/trek_real10.py" "$B/trek-0472" "$R/trek-real10-0472.json" > "$S/logs/real10.log" 2>&1
fi
if ! skip ax; then
  quiet; say "ax"
  python3 -I "$HERE/ax_trek.py" "$B/trek-0472" "$B/axprobe" "$R/trek-accessibility-0472.json" "0.4.72" > "$S/logs/ax.log" 2>&1
  quiet
  python3 -I "$HERE/ax_trek.py" "$B/trek-0471" "$B/axprobe" "$R/trek-accessibility-0472.json" "0.4.71" >> "$S/logs/ax.log" 2>&1
fi
if ! skip first; then
  quiet; say "first run (real Claude Code)"
  REAL=1 python3 -I "$HERE/first_run.py" "$B/trek-0472" "$R/first-run-0472.json" "$S/first-run-shots" > "$S/logs/first.log" 2>&1
fi
if ! skip tokens; then
  quiet; say "tokens"
  python3 -I "$HERE/tokens_hi.py" "$B/with-mcp" "$R/tokens-hi-0472.json" > "$S/logs/tokens.log" 2>&1
fi
if ! skip apps; then
  say "updated competitor apps"
  APPPROBE="$B/appprobe" AXPROBE="$B/axprobe" AX_WAIT=8 RUNS=3 SETTLE=25 CPU_SECS=30 \
    python3 -I "$HERE/measure_apps.py" "$R/apps.json" "$S/app-shots" Cursor Antigravity "VS Code" Capy > "$S/logs/apps.log" 2>&1
  APPPROBE="$B/appprobe" AXPROBE="$B/axprobe" AX_WAIT=8 python3 -I "$HERE/ax_pass.py" "$R/ax-pass.json" Cursor Antigravity "VS Code" Capy >> "$S/logs/apps.log" 2>&1
fi
say done
