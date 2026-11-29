#!/bin/bash
# The 29 Nov same-model head-to-head: tb_or.py unchanged (15 tasks, 5 harnesses + the untouched
# baseline, DeepSeek V4 Flash via OpenRouter, 25-minute cap, two runs at a time, a spend guard),
# with Trek 0.4.72's trek-bench. Starts the Colima profile and the LiteLLM proxy, stops both after.
# usage: tb_or_0472.sh <scratch> <results_dir>   (CAP_USD, default 9.5: the run's own cap under $10)
set -u
S="$1"; R="$2"; HERE="$(cd "$(dirname "$0")" && pwd)"
CAP="${CAP_USD:-9.5}"
echo "start $(date) load $(sysctl -n vm.loadavg) free $(df -g / | awk 'NR==2{print $4}') GB"
colima start tblocal >> "$S/logs/colima.log" 2>&1 || { echo "colima failed"; exit 1; }
docker context use colima-tblocal > /dev/null
KEY=$(openssl rand -hex 16); printf 'sk-%s' "$KEY" > "$S/proxy-key-file"; chmod 600 "$S/proxy-key-file"
OPENROUTER_API_KEY=$(cat ~/.trek-bench/openrouter.key) LITELLM_MASTER_KEY="sk-$KEY" nohup uvx --from 'litellm[proxy]' litellm \
  --config "$HERE/litellm-openrouter.yaml" --host 0.0.0.0 --port 4300 > "$S/logs/litellm-or.log" 2>&1 < /dev/null &
echo $! > "$S/litellm.pid"
for i in $(seq 1 90); do curl -s -m 3 127.0.0.1:4300/health/liveliness > /dev/null && break; sleep 5; done
echo "proxy up: $(curl -s -m 3 127.0.0.1:4300/health/liveliness)"
MAX_LOAD=5 MIN_FREE_GB=40 CAP_USD="$CAP" PROXY_KEY_FILE="$S/proxy-key-file" TREK_BENCH="$S/bin/trek-bench-0472" \
  python3 -I "$HERE/tb_or.py" "$S/tb/terminal-bench-cpu-only" ~/Developer/trek-bench-study/jobs-or-2026-11-29 "$R/tb-openrouter-0472.json"
echo "tb done $(date) load $(sysctl -n vm.loadavg)"
kill "$(cat "$S/litellm.pid")" 2>/dev/null; lsof -ti tcp:4300 | xargs kill 2>/dev/null
colima stop tblocal >> "$S/logs/colima.log" 2>&1
rm -f "$S/proxy-key-file"
echo "stopped colima and litellm $(date)"
