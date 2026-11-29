#!/usr/bin/env python3
"""Tokens Claude Code sends for "hi": bare, and with Trek's exact flags.

Trek's flags are read from the argv of a Claude Code session an isolated Trek started (throwaway
data folder, real agents, trek-mcp beside the binary so its MCP servers answer to that isolated
app, never the owner's). Then, in an empty git repo, with the owner's user config the same for
every run: `claude -p hi --output-format json --strict-mcp-config --model M --effort low`, twice
each bare, bare with ENABLE_TOOL_SEARCH=true, and with Trek's flags (and its environment flags).
Usage: python3 -I tokens_hi.py <trek_bin_dir_with_trek_and_trek-mcp> <out.json>
"""
import importlib.machinery, importlib.util, json, os, shlex, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
loader = importlib.machinery.SourceFileLoader("agentcli", str(ROOT / "bin" / "agent-cli"))
spec = importlib.util.spec_from_loader("agentcli", loader)
ac = importlib.util.module_from_spec(spec)
loader.exec_module(ac)
MODEL = os.environ.get("MODEL", "claude-opus-5-5")
KEEP = ("--append-system-prompt", "--mcp-config", "--add-dir", "--disallowedTools")


def claude_child(pid):
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,comm="], capture_output=True, text=True).stdout
    kids = {}
    for l in out.splitlines():
        p, pp, c = l.split(None, 2)
        kids.setdefault(int(pp), []).append((int(p), c))
    todo = [pid]
    while todo:
        p = todo.pop()
        for k, c in kids.get(p, []):
            if os.path.basename(c) == "claude":
                return k
            todo.append(k)
    return None


def flags_of(pid):
    """Trek's flags from the session's argv (KERN_PROCARGS2 via ps can't split args: use sysctl through Python)."""
    import ctypes
    libc = ctypes.CDLL(None)
    mib = (ctypes.c_int * 3)(1, 49, pid)  # CTL_KERN, KERN_PROCARGS2
    size = ctypes.c_size_t(0)
    libc.sysctl(mib, 3, None, ctypes.byref(size), None, 0)
    buf = ctypes.create_string_buffer(size.value)
    libc.sysctl(mib, 3, buf, ctypes.byref(size), None, 0)
    raw = buf.raw[:size.value]
    argc = int.from_bytes(raw[:4], "little")
    parts = raw[4:].split(b"\0")
    parts = [p for p in parts if p != b""]
    argv = [p.decode(errors="replace") for p in parts[1:1 + argc]]  # parts[0] is the exec path
    env = [p.decode(errors="replace") for p in parts[1 + argc:]]
    flags = []
    for i, a in enumerate(argv):
        if a in KEEP and i + 1 < len(argv):
            flags += [a, argv[i + 1]]
    envf = {k: v for k, v in (e.split("=", 1) for e in env if "=" in e) if k in ("ENABLE_TOOL_SEARCH", "CLAUDE_CODE_ENTRYPOINT")}
    return argv, flags, envf


def hi(repo, extra, env_extra, label):
    env = {**os.environ, **env_extra}
    env.pop("CLAUDECODE", None)
    cmd = ["claude", "-p", "hi", "--output-format", "json", "--strict-mcp-config", "--model", MODEL, "--effort", "low", *extra]
    p = subprocess.run(cmd, cwd=repo, env=env, capture_output=True, text=True, timeout=300)
    try:
        u = json.loads(p.stdout)["usage"]
    except (ValueError, KeyError):
        return {"run": label, "error": (p.stdout + p.stderr)[-300:]}
    tot = u.get("input_tokens", 0) + u.get("cache_creation_input_tokens", 0) + u.get("cache_read_input_tokens", 0)
    return {"run": label, "input_total": tot, **{k: u.get(k) for k in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens")}}


def main():
    bin_dir, out_path = Path(sys.argv[1]), sys.argv[2]
    work = Path(tempfile.mkdtemp(prefix="trek-tokens-"))
    proj = work / "tok-project"
    repo = work / "tok-repo"
    for d in (proj, repo):
        d.mkdir()
        subprocess.run(["git", "init", "-q"], cwd=d)
    t = ac.PerfTrek(bin_dir / "trek", work, "tokens", force_active=True, test_display=True)
    (t.data / "settings.toml").write_text(ac.PERF_SETTINGS.replace('default_agent = "direct:mock"', 'default_agent = "claude-code"'))
    t.env.pop("TREK_MOCK_AGENT", None)
    t.env["TREK_REAL_AGENTS"] = "1"
    res = {"claude_code_version": subprocess.run(["claude", "--version"], capture_output=True, text=True).stdout.strip(),
           "date": time.strftime("%Y-%m-%d"), "model": MODEL, "runs": []}
    with t:
        t.wait_line("startup", timeout=120)
        t.batch([f"route project:{proj}", "new", "send Reply with just the word ok."], timeout=120)
        t.batch(["wait idle 180000"], timeout=200)
        pid = claude_child(t.proc.pid)
        if not pid:
            res["error"] = "no Claude Code session under the isolated Trek"
        else:
            argv, flags, envf = flags_of(pid)
            res["trek_flags"] = {flags[i]: (len(flags[i + 1]) if flags[i] == "--append-system-prompt" else
                                            ("<isolated app's MCP config>" if flags[i] == "--mcp-config" else flags[i + 1]))
                                 for i in range(0, len(flags), 2)}
            res["trek_env"] = envf
            res["trek_argv_flags"] = [a for a in argv if a.startswith("--")]
            mcp = flags[flags.index("--mcp-config") + 1] if "--mcp-config" in flags else None
            if mcp and os.path.exists(mcp):
                try:
                    res["trek_mcp_servers"] = sorted(json.load(open(mcp)).get("mcpServers", {}))
                except ValueError:
                    pass
            for i in (1, 2):
                res["runs"].append(hi(repo, [], {}, f"bare-{i}"))
            for i in (1, 2):
                res["runs"].append(hi(repo, [], {"ENABLE_TOOL_SEARCH": "true"}, f"barets-{i}"))
            for i in (1, 2):
                res["runs"].append(hi(repo, flags, envf, f"trek-{i}"))
    res["what"] = ("'hi' with `claude -p --output-format json --strict-mcp-config --model " + MODEL + " --effort low` in an empty git repo, the owner's user config the same in every run. "
                   "bare = no flags; barets = bare with ENABLE_TOOL_SEARCH=true; trek = the flags an isolated Trek gave its Claude Code session "
                   "(--append-system-prompt, --mcp-config with its own servers, --add-dir, --disallowedTools) and its environment flags.")
    json.dump(res, open(out_path, "w"), indent=1)
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
