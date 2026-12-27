// Written by trek-core's `the_phones_demo_study_cards_are_current` test
// (TREK_WRITE_FIXTURES=1 cargo test -p trek-core demo_study_cards). Don't edit by hand.

/// A study session's answers as a Mac sends them: each question a `trek-html` card page.
enum StudyDemo {
    static let first = ###"""
Let's find where you are before we start. Answer on the card: pick one, say how sure you are.

```trek-html
<!doctype html><html><head><meta charset="utf-8"><meta name="trek-bare" content="1"><title>Study</title>
<link rel="stylesheet" href="/_trek/katex/katex.min.css">
<script defer src="/_trek/katex/katex.min.js"></script>
<script defer src="/_trek/katex/auto-render.min.js"></script>
<style>
:root{--line:var(--trek-border);--ease:cubic-bezier(.23,1,.32,1);--t:.15s var(--ease);--wash:color-mix(in srgb,var(--trek-fg) 6%,transparent);--firm:color-mix(in srgb,var(--trek-fg) 50%,transparent);--ok:var(--trek-positive,#2f9e5f);--no:var(--trek-negative,#d64545)}
body{margin:0;padding:14px 16px 16px;background:transparent;color:var(--trek-fg);font:14px/1.5 var(--trek-font,system-ui)}
#card{display:flex;flex-direction:column;gap:14px}
.where{display:flex;align-items:center;gap:10px;font-size:12px;color:var(--trek-muted)}
.where .bar{flex:1;max-width:160px;height:4px;border-radius:2px;background:var(--line);overflow:hidden}
.where .bar i{display:block;height:100%;background:var(--firm);border-radius:2px}
.tag{font-size:11px;padding:0 7px;border:1px solid var(--line);border-radius:999px}
.src{margin-top:-10px;font-size:12px;color:var(--trek-muted)}
.q{font-size:16px;font-weight:600;line-height:1.4;text-wrap:pretty}
.q p,.q ul,.q ol{margin:0}.q>*+*{margin-top:8px}.q ul,.q ol{padding-left:20px}
code{font-family:var(--trek-mono,ui-monospace,monospace);font-size:.92em}
pre{margin:0;padding:8px 12px;border-radius:8px;background:var(--wash);overflow-x:auto;font:400 13px/1.45 var(--trek-mono,ui-monospace,monospace)}
.opts{display:flex;flex-direction:column;gap:6px;margin-top:-2px}
.opt{display:flex;gap:10px;align-items:flex-start;width:100%;box-sizing:border-box;padding:9px 12px;border:1px solid var(--line);border-radius:10px;background:transparent;color:inherit;font:inherit;text-align:left;cursor:pointer;transition:border-color var(--t),background-color var(--t)}
.opt:hover{border-color:color-mix(in srgb,var(--trek-fg) 28%,transparent)}
.opt:active{transform:scale(.99)}
.opt.on{border-color:var(--firm);background:var(--wash)}
.key{flex:none;width:20px;height:20px;margin-top:1px;border-radius:6px;border:1px solid var(--line);display:grid;place-items:center;font-size:11px;font-weight:600;color:var(--trek-muted);transition:background-color var(--t),color var(--t),border-color var(--t)}
.opt.on .key{background:var(--trek-fg);border-color:var(--trek-fg);color:var(--trek-bg)}
.mark{margin-left:auto;padding-left:8px;font-weight:600}
.mark.ok{color:var(--ok)}.mark.no{color:var(--no)}
.opt.right{border-color:var(--ok);background:color-mix(in srgb,var(--ok) 9%,transparent)}
.opt.wrong{border-color:var(--no);background:color-mix(in srgb,var(--no) 8%,transparent)}
.label{display:flex;justify-content:space-between;align-items:baseline;font-size:12px;color:var(--trek-muted);margin-bottom:6px}
.label b{font-weight:500;color:var(--trek-fg)}
.box{position:relative}
textarea,.ans{display:block;width:100%;box-sizing:border-box;min-height:64px;resize:vertical;padding:9px 12px;border:1px solid var(--line);border-radius:10px;background:transparent;color:inherit;font:inherit;line-height:1.5;transition:border-color var(--t)}
input.ans{min-height:0;padding:7px 12px}
textarea.code{min-height:96px;font:400 13px/1.45 var(--trek-mono,ui-monospace,monospace);tab-size:4}
.talk textarea{padding-right:44px}
textarea::placeholder,.ans::placeholder{color:var(--trek-muted)}
textarea:focus,.ans:focus{outline:none;border-color:var(--firm)}
.mic{position:absolute;right:7px;bottom:7px;width:28px;height:28px;display:grid;place-items:center;border:0;border-radius:8px;background:transparent;color:var(--trek-muted);cursor:pointer;transition:background-color var(--t),color var(--t)}
.mic:hover{color:var(--trek-fg);background:var(--wash)}
.mic.on{color:var(--trek-bg);background:var(--trek-fg)}
.mic.on svg{animation:beat 1.2s var(--ease) infinite}
.mic.wait{opacity:.6;cursor:progress}
.mic:disabled{display:none}
.listening textarea{border-color:var(--firm)}
.sure{display:flex;gap:2px;padding:2px;border-radius:8px;background:var(--wash);width:max-content;max-width:100%;flex-wrap:wrap}
.sure button{border:0;background:transparent;color:var(--trek-muted);padding:4px 10px;border-radius:6px;font:inherit;font-size:12.5px;cursor:pointer;transition:background-color var(--t),color var(--t)}
.sure button:hover{color:var(--trek-fg)}
.sure button.on{background:color-mix(in srgb,var(--trek-fg) 12%,transparent);color:var(--trek-fg);font-weight:500}
.foot{display:flex;gap:8px;align-items:center;flex-wrap:wrap;padding-top:2px}
.foot .note{margin-right:auto;font-size:12px;color:var(--trek-muted)}
.btn{font:inherit;font-size:13px;padding:6px 14px;border-radius:8px;border:1px solid var(--line);background:transparent;color:inherit;cursor:pointer;transition:transform .12s var(--ease),opacity var(--t)}
.btn:hover{background:var(--wash)}
.btn:active{transform:scale(.97)}
.btn.go{background:var(--trek-fg);border-color:var(--trek-fg);color:var(--trek-bg);font-weight:500}
.btn:disabled{opacity:.4;cursor:default;transform:none}
kbd{font:inherit;font-size:11px;opacity:.6;margin-left:6px}
.sent{display:flex;align-items:center;gap:8px;font-size:12.5px;color:var(--trek-muted);animation:in .18s var(--ease)}
.sent svg{flex:none;color:var(--ok)}
.done .opt,.done textarea,.done .sure button{cursor:default}
.done .opt:disabled,.done .sure button:disabled{opacity:1}
.done .opt:not(.on){opacity:.55}
.done .opt.on,.done .opt.right,.done .opt.wrong{opacity:1}
.done .sure button:not(.on){opacity:.55}
.done textarea{resize:none}
[hidden]{display:none!important}
.kept{padding:9px 12px;border:1px solid var(--line);border-radius:10px;line-height:1.5;overflow-wrap:anywhere}
.kept p,.kept ul,.kept ol{margin:0}
.kept>*+*{margin-top:6px}
.kept ul,.kept ol{padding-left:20px}
.kept code{padding:1px 4px;border-radius:4px;background:var(--wash)}
.kept pre code{padding:0;background:none}
.kept .katex-display{margin:.4em 0;overflow-x:auto;overflow-y:hidden}
.why{padding:9px 12px;border-radius:10px;background:var(--wash);animation:in .18s var(--ease)}
.why .kept{padding:0;border:0}
.sol{border:1px solid var(--line);border-radius:10px;padding:8px 12px}
.sol summary{cursor:pointer;font-size:12px;color:var(--trek-muted)}
.sol .kept{margin-top:6px;padding:0;border:0}
@keyframes in{from{opacity:0;transform:translateY(2px)}}
@keyframes beat{50%{transform:scale(.86)}}
@media (prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important}}
</style></head><body>
<div id="card"></div>
<script>
const DATA = {"answer":"B","difficulty":"","explanation":"Flour is 3/2 of the sugar, so 5 × 1.5 = 7.5 cups.","kind":"question","language":"","options":["6 cups","7.5 cups","9 cups","10 cups"],"prompt":"A recipe uses 3 cups of flour for every 2 cups of sugar. How much flour goes with 5 cups of sugar?","solution":"","source":"","step":"Step 1 of 4 · Ratios","targets":[],"type":"choice"};
const LABEL = {question: "Question", predict: "Predict", check: "Check", problem: "Problem", quiz: "Quiz"}[DATA.kind] || "Question";
const problem = DATA.kind === "problem";
const TYPE = problem ? "problem" : ["choice", "truefalse", "fill", "short", "code", "written"].indexOf(DATA.type) >= 0 ? DATA.type : (DATA.options || []).length ? "choice" : "written";
const tf = TYPE === "truefalse", OPTS = tf ? ["True", "False"] : TYPE === "choice" ? DATA.options || [] : [];
const SHOWN = tf ? ["True", "False"] : OPTS;
const choice = OPTS.length > 0, typed = ["fill", "short", "code"].indexOf(TYPE) >= 0;
const KEY = String(DATA.answer || "").trim(), lower = KEY.toLowerCase();
const keyAt = tf ? (lower === "true" ? 0 : lower === "false" ? 1 : -1)
: TYPE === "choice" && /^[A-Z]$/.test(KEY) && KEY.charCodeAt(0) - 65 < OPTS.length ? KEY.charCodeAt(0) - 65 : -1;
const graded = keyAt >= 0, keyed = graded || (!problem && KEY !== "");
const SURE = [["Guessing", 20, "Guessing"], ["Unsure", 45, "Unsure"], ["Fairly sure", 70, "Fairly sure"], ["Sure", 95, "Sure"]];
const DIFF = DATA.difficulty ? DATA.difficulty.charAt(0).toUpperCase() + DATA.difficulty.slice(1) : "";
const HEAD = [LABEL, DATA.step, DATA.kind === "quiz" ? DIFF : ""].filter(Boolean).join(" · ") + (DATA.targets.length ? " [" + DATA.targets.join(", ") + "]" : "");
const mac = /Mac|iPhone|iPad/.test(navigator.platform);
const el = (t, c, s) => { const e = document.createElement(t); if (c) e.className = c; if (s != null) e.textContent = s; return e; };
const card = document.getElementById("card");
const T = window.trek || {};
const inThread = typeof T.send === "function" && T.inThread === true;
let pick = null, sure = null, closed = false, sends = 0;
if (DATA.step || DIFF) {
const w = el("div", "where"), m = (DATA.step || "").match(/(\d+)\s*of\s*(\d+)/i);
if (DATA.step) w.append(el("span", null, DATA.step));
if (!inThread && m && +m[2] > 0) { const b = el("span", "bar"), i = el("i"); i.style.width = Math.min(100, 100 * m[1] / m[2]) + "%"; b.append(i); w.append(b); }
if (DIFF) w.append(el("span", "tag", {easy: "Easy", medium: "Medium", hard: "Hard"}[DATA.difficulty] || DIFF));
card.append(w);
}
const SPAN = /\$\$[\s\S]+?\$\$|\\\[[\s\S]+?\\\]|\\\([\s\S]+?\\\)|\$[^$\n]+?\$/g;
const INLINE = /(`[^`\n]+`)|\*\*([^*\n]+?)\*\*|\*([^*\s][^*\n]*?)\*|(?<![\w\\])_([^_\n]+?)_(?!\w)|\u0000(\d+)\u0000/g;
function inline(parent, s, maths) {
const re = new RegExp(INLINE.source, "g");
let at = 0, m;
while ((m = re.exec(s))) {
if (m.index > at) parent.append(document.createTextNode(s.slice(at, m.index)));
if (m[1]) parent.append(el("code", null, m[1].slice(1, -1)));
else if (m[2] != null) { const b = el("strong"); inline(b, m[2], maths); parent.append(b); }
else if (m[3] != null || m[4] != null) { const i = el("em"); inline(i, m[3] != null ? m[3] : m[4], maths); parent.append(i); }
else parent.append(document.createTextNode(maths[+m[5]]));
at = m.index + m[0].length;
}
if (at < s.length) parent.append(document.createTextNode(s.slice(at)));
}
function md(text, cls) {
const maths = [], box = el("div", cls);
const lines = text.replace(SPAN, x => "\u0000" + (maths.push(x) - 1) + "\u0000").split("\n");
let list = null, para = null, code = null;
for (const line of lines) {
if (/^\s*(```|~~~)/.test(line)) {
if (code) code = null; else { const pre = el("pre"); code = el("code"); pre.append(code); box.append(pre); list = para = null; }
continue;
}
if (code) { code.textContent += (code.textContent ? "\n" : "") + line.replace(/\u0000(\d+)\u0000/g, (_, n) => maths[+n]); continue; }
const item = line.match(/^\s*([-*•]|\d+[.)])\s+(.*)$/);
if (item) {
const tag = /\d/.test(item[1]) ? "ol" : "ul";
if (!list || list.tag !== tag) { list = el(tag); list.tag = tag; box.append(list); }
const li = el("li"); inline(li, item[2], maths); list.append(li); para = null;
} else if (!line.trim()) list = para = null;
else {
list = null;
if (para) para.append(el("br")); else { para = el("p"); box.append(para); }
inline(para, line, maths);
}
}
return box;
}
const kept = text => md(text, "kept");
function line(parent, text) { const maths = []; inline(parent, text.replace(SPAN, x => "\u0000" + (maths.push(x) - 1) + "\u0000"), maths); return parent; }
const fenced = (code, lang) => { let f = "```"; while (code.indexOf(f) >= 0) f += "`"; return "\n" + f + (lang || "") + "\n" + code + "\n" + f; };
if (DATA.source) card.append(el("div", "src", DATA.source));
card.append(md(DATA.prompt, "q"));
const rows = [];
if (choice) {
const box = el("div", "opts");
SHOWN.forEach((o, i) => {
const r = el("button", "opt");
r.type = "button";
r.mark = el("span", "mark");
r.append(el("span", "key", tf ? o.charAt(0) : String.fromCharCode(65 + i)), line(el("span"), o), r.mark);
r.onclick = () => choose(i);
rows.push(r); box.append(r);
});
card.append(box);
}
function choose(i) { if (closed || i < 0 || i >= rows.length) return; pick = i; rows.forEach((x, j) => x.classList.toggle("on", j === i)); sync(); keepSoon(); }
let ans = null;
const abox = el("div", "box");
if (typed) {
const f = el("div"), l = el("div", "label"), code = TYPE === "code";
l.append(el("b", null, code ? "Your code" : "Your answer"), el("span", null, code ? DATA.language || "" : TYPE === "fill" ? "fill in the blank" : "a few lines"));
ans = el(TYPE === "fill" ? "input" : "textarea", "ans" + (code ? " code" : ""));
if (TYPE === "fill") ans.type = "text";
ans.placeholder = code ? "Write your code here" : "Your answer";
if (code) {
ans.spellcheck = false;
ans.onkeydown = e => {
if (e.key !== "Tab" || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey) return;
e.preventDefault();
const a = ans.selectionStart, b = ans.selectionEnd;
ans.value = ans.value.slice(0, a) + "    " + ans.value.slice(b);
ans.selectionStart = ans.selectionEnd = a + 4; ans.oninput();
};
}
abox.append(ans); f.append(l, abox); card.append(f);
}
const keyBox = el("div"); keyBox.hidden = true; card.append(keyBox);
const field = el("div"), label = el("div", "label"), wrap = el("div", "box"), work = el("textarea");
const written = TYPE === "written" && DATA.kind === "quiz";
label.append(el("b", null, problem ? "Your working" : DATA.kind === "predict" ? "Your prediction" : written ? "Your answer" : "Your thinking"),
el("span", null, problem ? "send it in pieces as you go" : choice || typed ? "optional · messy is fine" : "messy is fine"));
work.placeholder = problem ? "What you notice, what you try, where you're stuck…" : DATA.kind === "predict" ? "What do you expect the next move is, and why?"
: choice || typed ? "Why this answer? What made you unsure?" : written ? "Write your answer, and how you got there." : "Think out loud: what comes to mind, what you're unsure of.";
wrap.append(work); field.append(label, wrap); card.append(field);
let mic = null, before = null, taking = false;
const joined = (base, said) => { said = (said || "").trim(); return !said ? base : base + (base && !/\s$/.test(base) ? " " : "") + said; };
if (T.canDictate && typeof T.dictate === "function") {
field.classList.add("talk");
mic = el("button", "mic"); mic.type = "button"; mic.title = "Dictate"; mic.setAttribute("aria-label", "Dictate");
mic.innerHTML = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M19 10v1a7 7 0 0 1-14 0v-1"/><path d="M12 18v4"/></svg>';
mic.onclick = () => { if (!closed && !T.dictate(!taking)) note.textContent = "Couldn't start dictation: click the mic again."; };
wrap.append(mic);
window.addEventListener("trekdictation", e => {
const d = (e && e.detail) || {};
if (closed) return;
if (d.state === "asking" || d.state === "listening" || d.state === "finishing") {
if (before === null) before = work.value;
taking = d.state !== "finishing";
if (d.state !== "asking") work.value = joined(before, d.text);
mic.classList.toggle("on", d.state === "listening");
mic.classList.toggle("wait", d.state !== "listening");
mic.title = d.state === "listening" ? "Stop dictating" : "Dictate";
field.classList.toggle("listening", d.state !== "asking");
} else {
if (before !== null) work.value = d.state === "done" ? joined(before, d.text) : before;
before = null; taking = false;
mic.classList.remove("on", "wait"); mic.title = "Dictate"; field.classList.remove("listening");
if (d.error) note.textContent = d.error;
keepSoon();
}
sync();
});
}
const sureRow = el("div", "sure");
if (!problem) {
const f = el("div"), l = el("div", "label");
l.append(el("b", null, "How sure are you?"));
SURE.forEach(([,, name], i) => {
const b = el("button", null, name); b.type = "button";
b.onclick = () => { if (!closed) setSure(i); };
sureRow.append(b);
});
f.append(l, sureRow); card.append(f);
}
function setSure(i) { sure = i; [...sureRow.children].forEach((x, j) => x.classList.toggle("on", j === i)); keepSoon(); }
const solved = el("div"); solved.hidden = true; card.append(solved);
const foot = el("div", "foot"), note = el("span", "note");
foot.append(note); card.append(foot);
const button = (text, go, fn) => { const b = el("button", "btn" + (go ? " go" : ""), text); b.type = "button"; b.onclick = fn; foot.append(b); return b; };
const MATH = {delimiters: [{left: "$$", right: "$$", display: true}, {left: "\\[", right: "\\]", display: true},
{left: "$", right: "$", display: false}, {left: "\\(", right: "\\)", display: false}], throwOnError: false};
const typeset = n => { if (window.renderMathInElement) renderMathInElement(n, MATH); };
const keyName = () => tf ? OPTS[keyAt] : String.fromCharCode(65 + keyAt);
const plain = s => s.trim().toLowerCase().replace(/\s+/g, " ").replace(/[.!]$/, "");
function reveal(lines) {
if (graded) rows.forEach((r, i) => {
if (i === keyAt) { r.classList.add("right"); r.mark.className = "mark ok"; r.mark.textContent = "✓"; }
else if (i === pick) { r.classList.add("wrong"); r.mark.className = "mark no"; r.mark.textContent = "✗"; }
});
const why = el("div", "why"), head = (name, mark) => { const h = el("div", "label"); h.append(el("b", null, name), el("span", mark ? "mark ok" : null, mark ? "✓" : "")); return h; };
if (keyed && !graded) why.append(head("The answer", TYPE === "fill" && ans && plain(ans.value) === plain(KEY)), kept(TYPE === "code" ? fenced(KEY, DATA.language) : KEY));
if (keyed && DATA.explanation) why.append(head("Why"), kept(DATA.explanation));
if (why.children.length) { keyBox.append(why); keyBox.hidden = false; typeset(why); }
if (problem && DATA.solution && lines.some(l => /^Status: (I think I've solved it|gave up)$/.test(l))) {
const d = el("details", "sol"); d.open = true;
d.append(el("summary", null, "Model solution"), kept(DATA.solution));
solved.append(d); solved.hidden = false; typeset(d);
}
}
const OWN = new Map([["I don't know", "I don't know"], ["(in my thinking)", "(in my thinking)"], ["not given", "not given"],
["I think I've solved it", "I think I've solved it"], ["gave up", "gave up"], ...(tf ? OPTS.map((o, i) => [o, SHOWN[i]]) : []),
...SURE.map(([name, n, shown]) => [name + " (" + n + "%)", shown + " (" + n + "%)"])]);
const said = l => { const v = l.replace(/^[^:]+: /, ""); return /^\s*\n?`{3}/.test(v) ? "your code" : OWN.get(v) || v.split("\n").filter(Boolean)[0] || v; };
function close(lines, here) {
closed = true; card.classList.add("done"); work.readOnly = true;
if (typeof T.keep === "function") T.keep(here ? JSON.stringify({pick, sure, work: work.value, ans: ans ? ans.value : "", sent: lines}) : "");
if (work.value.trim()) { const k = kept(work.value); work.hidden = true; wrap.append(k); typeset(k); }
else field.hidden = true;
if (ans) { ans.readOnly = true; if (ans.value.trim()) { const k = kept(TYPE === "code" ? fenced(ans.value, DATA.language) : ans.value); ans.hidden = true; abox.append(k); typeset(k); } }
if (mic) { if (taking) T.dictate(false); mic.disabled = true; }
card.querySelectorAll("button").forEach(b => b.disabled = true);
reveal(lines);
const s = el("div", "sent");
s.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M20 6 9 17l-5-5"/></svg>';
s.append(el("span", null, (here ? inThread ? "Answered here, not sent" : "Answered" : "Sent") + " · " + lines.filter(l => !/^Result: /.test(l)).map(said).join(" · ")));
foot.replaceWith(s); typeset(s);
}
const goOn = () => { note.textContent = sends === 1 ? "Sent · keep going" : "Sent {n} times · keep going".replace("{n}", sends); };
function send(lines, done) {
const text = [HEAD, ...lines, "Working: " + (work.value.trim() || "(none)")].join("\n");
if (!inThread || !T.send(text)) {
if (done && (keyed || (problem && !inThread))) { close(lines, true); return; }
note.textContent = inThread ? "Couldn't send: copy your working into the composer." : "Answer it in a session";
return;
}
if (done) { close(lines, false); return; }
sends++; work.value = ""; before = taking ? "" : null; keepSoon();
goOn(); sync();
}
const sureLine = () => "Confidence: " + (sure === null ? "not given" : SURE[sure][0] + " (" + SURE[sure][1] + "%)");
const result = i => "Result: " + (i === keyAt ? "right" : (i === null ? "don't know" : "wrong") + " (key: " + keyName() + ")");
function answer() {
if (choice) return "Answer: " + (tf ? OPTS[pick] : String.fromCharCode(65 + pick) + ". " + OPTS[pick]);
if (!typed) return "Answer: (in my thinking)";
const v = ans.value.replace(/\s+$/, "");
return "Answer: " + (TYPE === "code" ? fenced(v, DATA.language) : v.trim());
}
let main;
if (problem) {
button("Hint", false, () => send(["Asking for: a hint"], false));
button("Send working", false, () => send(["Status: still working"], false));
button("Give up", false, () => send(["Status: gave up"], true));
main = button("Solved", true, () => send(["Status: I think I've solved it"], true));
} else {
button("I don't know", false, () => send(["Answer: I don't know", ...(graded ? [result(null)] : [])], true));
main = button(choice ? "Answer" : "Send", true, () => send([answer(), ...(graded ? [result(pick)] : []), sureLine()], true));
}
main.append(el("kbd", null, mac ? "⌘↩" : "Ctrl+Enter"));
function sync() { if (!closed) main.disabled = choice ? pick === null : typed ? !ans.value.trim() : !problem && !work.value.trim(); }
let keeping = null;
const draft = () => JSON.stringify({pick, sure, work: taking && before !== null ? before : work.value, ...(ans ? {ans: ans.value} : {})});
const keepNow = () => { keeping = null; if (!closed && typeof T.keep === "function") T.keep(pick === null && sure === null && !work.value && !(ans && ans.value) ? "" : draft()); };
const keepSoon = () => { if (keeping === null) keeping = setTimeout(keepNow, 250); };
work.oninput = () => { sync(); keepSoon(); }; if (ans) ans.oninput = work.oninput; sync();
(function restore() {
const sent = (Array.isArray(T.replies) ? T.replies : []).filter(r => typeof r === "string" && r.split("\n")[0] === HEAD);
const last = sent.find(r => /\nStatus: (I think I've solved it|gave up)\n/.test(r) || /\nAnswer: /.test(r)) || null;
let d = null;
if (!last) {
if (sent.length) { sends = sent.length; goOn(); }
try { d = typeof T.kept === "string" && T.kept ? JSON.parse(T.kept) : null; } catch (_) {}
if (!d || typeof d !== "object") return;
if (choice && Number.isInteger(d.pick)) choose(d.pick);
if (!problem && Number.isInteger(d.sure) && d.sure >= 0 && d.sure < SURE.length) setSure(d.sure);
if (typeof d.work === "string") work.value = d.work;
if (ans && typeof d.ans === "string") ans.value = d.ans;
sync();
if (Array.isArray(d.sent) && d.sent.every(l => typeof l === "string")) close(d.sent, true);
return;
}
const at = last.indexOf("\nWorking: "), body = at < 0 ? last : last.slice(0, at);
const thought = at < 0 ? "" : last.slice(at + 10);
const lines = [];
for (const l of body.split("\n").slice(1)) {
if (/^(Answer|Result|Confidence|Status|Asking for): /.test(l) || !lines.length) lines.push(l);
else lines[lines.length - 1] += "\n" + l;
}
for (const l of lines) {
let m;
if (choice && (m = l.match(tf ? /^Answer: (True|False)$/ : /^Answer: ([A-Z])\. /))) choose(tf ? OPTS.indexOf(m[1]) : m[1].charCodeAt(0) - 65);
if (ans && l.startsWith("Answer: ") && l !== "Answer: I don't know") { const v = l.slice(8); m = v.match(/^\n?(`{3,})[^\n]*\n([\s\S]*)\n\1$/); ans.value = m ? m[2] : v; }
if ((m = l.match(/^Confidence: (.+) \(\d+%\)$/))) { const i = SURE.findIndex(([n]) => n === m[1]); if (i >= 0) setSure(i); }
}
work.value = thought === "(none)" ? "" : thought;
close(lines, false);
})();
document.addEventListener("keydown", e => {
if (closed) return;
if ((e.metaKey || e.ctrlKey) && e.key === "Enter") { if (!main.disabled) { e.preventDefault(); main.click(); } return; }
if (!choice || e.target === work || (ans && e.target === ans) || e.metaKey || e.ctrlKey || e.altKey) return;
const k = e.key.toUpperCase();
const i = tf ? (k === SHOWN[0].charAt(0) || k === "1" ? 0 : k === SHOWN[1].charAt(0) || k === "2" ? 1 : -1) : /^[1-9]$/.test(k) ? +k - 1 : k.length === 1 ? k.charCodeAt(0) - 65 : -1;
if (i >= 0 && i < rows.length) { e.preventDefault(); choose(i); rows[i].focus(); }
});
window.addEventListener("load", () => typeset(card));
</script></body></html>

```

"""###

    static let second = ###"""
That's it: the ratio stays the same, so you scale both sides by the same number.

Now in your own words.

```trek-html
<!doctype html><html><head><meta charset="utf-8"><meta name="trek-bare" content="1"><title>Study</title>
<link rel="stylesheet" href="/_trek/katex/katex.min.css">
<script defer src="/_trek/katex/katex.min.js"></script>
<script defer src="/_trek/katex/auto-render.min.js"></script>
<style>
:root{--line:var(--trek-border);--ease:cubic-bezier(.23,1,.32,1);--t:.15s var(--ease);--wash:color-mix(in srgb,var(--trek-fg) 6%,transparent);--firm:color-mix(in srgb,var(--trek-fg) 50%,transparent);--ok:var(--trek-positive,#2f9e5f);--no:var(--trek-negative,#d64545)}
body{margin:0;padding:14px 16px 16px;background:transparent;color:var(--trek-fg);font:14px/1.5 var(--trek-font,system-ui)}
#card{display:flex;flex-direction:column;gap:14px}
.where{display:flex;align-items:center;gap:10px;font-size:12px;color:var(--trek-muted)}
.where .bar{flex:1;max-width:160px;height:4px;border-radius:2px;background:var(--line);overflow:hidden}
.where .bar i{display:block;height:100%;background:var(--firm);border-radius:2px}
.tag{font-size:11px;padding:0 7px;border:1px solid var(--line);border-radius:999px}
.src{margin-top:-10px;font-size:12px;color:var(--trek-muted)}
.q{font-size:16px;font-weight:600;line-height:1.4;text-wrap:pretty}
.q p,.q ul,.q ol{margin:0}.q>*+*{margin-top:8px}.q ul,.q ol{padding-left:20px}
code{font-family:var(--trek-mono,ui-monospace,monospace);font-size:.92em}
pre{margin:0;padding:8px 12px;border-radius:8px;background:var(--wash);overflow-x:auto;font:400 13px/1.45 var(--trek-mono,ui-monospace,monospace)}
.opts{display:flex;flex-direction:column;gap:6px;margin-top:-2px}
.opt{display:flex;gap:10px;align-items:flex-start;width:100%;box-sizing:border-box;padding:9px 12px;border:1px solid var(--line);border-radius:10px;background:transparent;color:inherit;font:inherit;text-align:left;cursor:pointer;transition:border-color var(--t),background-color var(--t)}
.opt:hover{border-color:color-mix(in srgb,var(--trek-fg) 28%,transparent)}
.opt:active{transform:scale(.99)}
.opt.on{border-color:var(--firm);background:var(--wash)}
.key{flex:none;width:20px;height:20px;margin-top:1px;border-radius:6px;border:1px solid var(--line);display:grid;place-items:center;font-size:11px;font-weight:600;color:var(--trek-muted);transition:background-color var(--t),color var(--t),border-color var(--t)}
.opt.on .key{background:var(--trek-fg);border-color:var(--trek-fg);color:var(--trek-bg)}
.mark{margin-left:auto;padding-left:8px;font-weight:600}
.mark.ok{color:var(--ok)}.mark.no{color:var(--no)}
.opt.right{border-color:var(--ok);background:color-mix(in srgb,var(--ok) 9%,transparent)}
.opt.wrong{border-color:var(--no);background:color-mix(in srgb,var(--no) 8%,transparent)}
.label{display:flex;justify-content:space-between;align-items:baseline;font-size:12px;color:var(--trek-muted);margin-bottom:6px}
.label b{font-weight:500;color:var(--trek-fg)}
.box{position:relative}
textarea,.ans{display:block;width:100%;box-sizing:border-box;min-height:64px;resize:vertical;padding:9px 12px;border:1px solid var(--line);border-radius:10px;background:transparent;color:inherit;font:inherit;line-height:1.5;transition:border-color var(--t)}
input.ans{min-height:0;padding:7px 12px}
textarea.code{min-height:96px;font:400 13px/1.45 var(--trek-mono,ui-monospace,monospace);tab-size:4}
.talk textarea{padding-right:44px}
textarea::placeholder,.ans::placeholder{color:var(--trek-muted)}
textarea:focus,.ans:focus{outline:none;border-color:var(--firm)}
.mic{position:absolute;right:7px;bottom:7px;width:28px;height:28px;display:grid;place-items:center;border:0;border-radius:8px;background:transparent;color:var(--trek-muted);cursor:pointer;transition:background-color var(--t),color var(--t)}
.mic:hover{color:var(--trek-fg);background:var(--wash)}
.mic.on{color:var(--trek-bg);background:var(--trek-fg)}
.mic.on svg{animation:beat 1.2s var(--ease) infinite}
.mic.wait{opacity:.6;cursor:progress}
.mic:disabled{display:none}
.listening textarea{border-color:var(--firm)}
.sure{display:flex;gap:2px;padding:2px;border-radius:8px;background:var(--wash);width:max-content;max-width:100%;flex-wrap:wrap}
.sure button{border:0;background:transparent;color:var(--trek-muted);padding:4px 10px;border-radius:6px;font:inherit;font-size:12.5px;cursor:pointer;transition:background-color var(--t),color var(--t)}
.sure button:hover{color:var(--trek-fg)}
.sure button.on{background:color-mix(in srgb,var(--trek-fg) 12%,transparent);color:var(--trek-fg);font-weight:500}
.foot{display:flex;gap:8px;align-items:center;flex-wrap:wrap;padding-top:2px}
.foot .note{margin-right:auto;font-size:12px;color:var(--trek-muted)}
.btn{font:inherit;font-size:13px;padding:6px 14px;border-radius:8px;border:1px solid var(--line);background:transparent;color:inherit;cursor:pointer;transition:transform .12s var(--ease),opacity var(--t)}
.btn:hover{background:var(--wash)}
.btn:active{transform:scale(.97)}
.btn.go{background:var(--trek-fg);border-color:var(--trek-fg);color:var(--trek-bg);font-weight:500}
.btn:disabled{opacity:.4;cursor:default;transform:none}
kbd{font:inherit;font-size:11px;opacity:.6;margin-left:6px}
.sent{display:flex;align-items:center;gap:8px;font-size:12.5px;color:var(--trek-muted);animation:in .18s var(--ease)}
.sent svg{flex:none;color:var(--ok)}
.done .opt,.done textarea,.done .sure button{cursor:default}
.done .opt:disabled,.done .sure button:disabled{opacity:1}
.done .opt:not(.on){opacity:.55}
.done .opt.on,.done .opt.right,.done .opt.wrong{opacity:1}
.done .sure button:not(.on){opacity:.55}
.done textarea{resize:none}
[hidden]{display:none!important}
.kept{padding:9px 12px;border:1px solid var(--line);border-radius:10px;line-height:1.5;overflow-wrap:anywhere}
.kept p,.kept ul,.kept ol{margin:0}
.kept>*+*{margin-top:6px}
.kept ul,.kept ol{padding-left:20px}
.kept code{padding:1px 4px;border-radius:4px;background:var(--wash)}
.kept pre code{padding:0;background:none}
.kept .katex-display{margin:.4em 0;overflow-x:auto;overflow-y:hidden}
.why{padding:9px 12px;border-radius:10px;background:var(--wash);animation:in .18s var(--ease)}
.why .kept{padding:0;border:0}
.sol{border:1px solid var(--line);border-radius:10px;padding:8px 12px}
.sol summary{cursor:pointer;font-size:12px;color:var(--trek-muted)}
.sol .kept{margin-top:6px;padding:0;border:0}
@keyframes in{from{opacity:0;transform:translateY(2px)}}
@keyframes beat{50%{transform:scale(.86)}}
@media (prefers-reduced-motion:reduce){*{transition:none!important;animation:none!important}}
</style></head><body>
<div id="card"></div>
<script>
const DATA = {"answer":"","difficulty":"","explanation":"","kind":"check","language":"","options":[],"prompt":"Why does multiplying both quantities by the same number keep the recipe the same?","solution":"","source":"","step":"Step 2 of 4 · Scaling","targets":[],"type":"short"};
const LABEL = {question: "Question", predict: "Predict", check: "Check", problem: "Problem", quiz: "Quiz"}[DATA.kind] || "Question";
const problem = DATA.kind === "problem";
const TYPE = problem ? "problem" : ["choice", "truefalse", "fill", "short", "code", "written"].indexOf(DATA.type) >= 0 ? DATA.type : (DATA.options || []).length ? "choice" : "written";
const tf = TYPE === "truefalse", OPTS = tf ? ["True", "False"] : TYPE === "choice" ? DATA.options || [] : [];
const SHOWN = tf ? ["True", "False"] : OPTS;
const choice = OPTS.length > 0, typed = ["fill", "short", "code"].indexOf(TYPE) >= 0;
const KEY = String(DATA.answer || "").trim(), lower = KEY.toLowerCase();
const keyAt = tf ? (lower === "true" ? 0 : lower === "false" ? 1 : -1)
: TYPE === "choice" && /^[A-Z]$/.test(KEY) && KEY.charCodeAt(0) - 65 < OPTS.length ? KEY.charCodeAt(0) - 65 : -1;
const graded = keyAt >= 0, keyed = graded || (!problem && KEY !== "");
const SURE = [["Guessing", 20, "Guessing"], ["Unsure", 45, "Unsure"], ["Fairly sure", 70, "Fairly sure"], ["Sure", 95, "Sure"]];
const DIFF = DATA.difficulty ? DATA.difficulty.charAt(0).toUpperCase() + DATA.difficulty.slice(1) : "";
const HEAD = [LABEL, DATA.step, DATA.kind === "quiz" ? DIFF : ""].filter(Boolean).join(" · ") + (DATA.targets.length ? " [" + DATA.targets.join(", ") + "]" : "");
const mac = /Mac|iPhone|iPad/.test(navigator.platform);
const el = (t, c, s) => { const e = document.createElement(t); if (c) e.className = c; if (s != null) e.textContent = s; return e; };
const card = document.getElementById("card");
const T = window.trek || {};
const inThread = typeof T.send === "function" && T.inThread === true;
let pick = null, sure = null, closed = false, sends = 0;
if (DATA.step || DIFF) {
const w = el("div", "where"), m = (DATA.step || "").match(/(\d+)\s*of\s*(\d+)/i);
if (DATA.step) w.append(el("span", null, DATA.step));
if (!inThread && m && +m[2] > 0) { const b = el("span", "bar"), i = el("i"); i.style.width = Math.min(100, 100 * m[1] / m[2]) + "%"; b.append(i); w.append(b); }
if (DIFF) w.append(el("span", "tag", {easy: "Easy", medium: "Medium", hard: "Hard"}[DATA.difficulty] || DIFF));
card.append(w);
}
const SPAN = /\$\$[\s\S]+?\$\$|\\\[[\s\S]+?\\\]|\\\([\s\S]+?\\\)|\$[^$\n]+?\$/g;
const INLINE = /(`[^`\n]+`)|\*\*([^*\n]+?)\*\*|\*([^*\s][^*\n]*?)\*|(?<![\w\\])_([^_\n]+?)_(?!\w)|\u0000(\d+)\u0000/g;
function inline(parent, s, maths) {
const re = new RegExp(INLINE.source, "g");
let at = 0, m;
while ((m = re.exec(s))) {
if (m.index > at) parent.append(document.createTextNode(s.slice(at, m.index)));
if (m[1]) parent.append(el("code", null, m[1].slice(1, -1)));
else if (m[2] != null) { const b = el("strong"); inline(b, m[2], maths); parent.append(b); }
else if (m[3] != null || m[4] != null) { const i = el("em"); inline(i, m[3] != null ? m[3] : m[4], maths); parent.append(i); }
else parent.append(document.createTextNode(maths[+m[5]]));
at = m.index + m[0].length;
}
if (at < s.length) parent.append(document.createTextNode(s.slice(at)));
}
function md(text, cls) {
const maths = [], box = el("div", cls);
const lines = text.replace(SPAN, x => "\u0000" + (maths.push(x) - 1) + "\u0000").split("\n");
let list = null, para = null, code = null;
for (const line of lines) {
if (/^\s*(```|~~~)/.test(line)) {
if (code) code = null; else { const pre = el("pre"); code = el("code"); pre.append(code); box.append(pre); list = para = null; }
continue;
}
if (code) { code.textContent += (code.textContent ? "\n" : "") + line.replace(/\u0000(\d+)\u0000/g, (_, n) => maths[+n]); continue; }
const item = line.match(/^\s*([-*•]|\d+[.)])\s+(.*)$/);
if (item) {
const tag = /\d/.test(item[1]) ? "ol" : "ul";
if (!list || list.tag !== tag) { list = el(tag); list.tag = tag; box.append(list); }
const li = el("li"); inline(li, item[2], maths); list.append(li); para = null;
} else if (!line.trim()) list = para = null;
else {
list = null;
if (para) para.append(el("br")); else { para = el("p"); box.append(para); }
inline(para, line, maths);
}
}
return box;
}
const kept = text => md(text, "kept");
function line(parent, text) { const maths = []; inline(parent, text.replace(SPAN, x => "\u0000" + (maths.push(x) - 1) + "\u0000"), maths); return parent; }
const fenced = (code, lang) => { let f = "```"; while (code.indexOf(f) >= 0) f += "`"; return "\n" + f + (lang || "") + "\n" + code + "\n" + f; };
if (DATA.source) card.append(el("div", "src", DATA.source));
card.append(md(DATA.prompt, "q"));
const rows = [];
if (choice) {
const box = el("div", "opts");
SHOWN.forEach((o, i) => {
const r = el("button", "opt");
r.type = "button";
r.mark = el("span", "mark");
r.append(el("span", "key", tf ? o.charAt(0) : String.fromCharCode(65 + i)), line(el("span"), o), r.mark);
r.onclick = () => choose(i);
rows.push(r); box.append(r);
});
card.append(box);
}
function choose(i) { if (closed || i < 0 || i >= rows.length) return; pick = i; rows.forEach((x, j) => x.classList.toggle("on", j === i)); sync(); keepSoon(); }
let ans = null;
const abox = el("div", "box");
if (typed) {
const f = el("div"), l = el("div", "label"), code = TYPE === "code";
l.append(el("b", null, code ? "Your code" : "Your answer"), el("span", null, code ? DATA.language || "" : TYPE === "fill" ? "fill in the blank" : "a few lines"));
ans = el(TYPE === "fill" ? "input" : "textarea", "ans" + (code ? " code" : ""));
if (TYPE === "fill") ans.type = "text";
ans.placeholder = code ? "Write your code here" : "Your answer";
if (code) {
ans.spellcheck = false;
ans.onkeydown = e => {
if (e.key !== "Tab" || e.shiftKey || e.metaKey || e.ctrlKey || e.altKey) return;
e.preventDefault();
const a = ans.selectionStart, b = ans.selectionEnd;
ans.value = ans.value.slice(0, a) + "    " + ans.value.slice(b);
ans.selectionStart = ans.selectionEnd = a + 4; ans.oninput();
};
}
abox.append(ans); f.append(l, abox); card.append(f);
}
const keyBox = el("div"); keyBox.hidden = true; card.append(keyBox);
const field = el("div"), label = el("div", "label"), wrap = el("div", "box"), work = el("textarea");
const written = TYPE === "written" && DATA.kind === "quiz";
label.append(el("b", null, problem ? "Your working" : DATA.kind === "predict" ? "Your prediction" : written ? "Your answer" : "Your thinking"),
el("span", null, problem ? "send it in pieces as you go" : choice || typed ? "optional · messy is fine" : "messy is fine"));
work.placeholder = problem ? "What you notice, what you try, where you're stuck…" : DATA.kind === "predict" ? "What do you expect the next move is, and why?"
: choice || typed ? "Why this answer? What made you unsure?" : written ? "Write your answer, and how you got there." : "Think out loud: what comes to mind, what you're unsure of.";
wrap.append(work); field.append(label, wrap); card.append(field);
let mic = null, before = null, taking = false;
const joined = (base, said) => { said = (said || "").trim(); return !said ? base : base + (base && !/\s$/.test(base) ? " " : "") + said; };
if (T.canDictate && typeof T.dictate === "function") {
field.classList.add("talk");
mic = el("button", "mic"); mic.type = "button"; mic.title = "Dictate"; mic.setAttribute("aria-label", "Dictate");
mic.innerHTML = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M19 10v1a7 7 0 0 1-14 0v-1"/><path d="M12 18v4"/></svg>';
mic.onclick = () => { if (!closed && !T.dictate(!taking)) note.textContent = "Couldn't start dictation: click the mic again."; };
wrap.append(mic);
window.addEventListener("trekdictation", e => {
const d = (e && e.detail) || {};
if (closed) return;
if (d.state === "asking" || d.state === "listening" || d.state === "finishing") {
if (before === null) before = work.value;
taking = d.state !== "finishing";
if (d.state !== "asking") work.value = joined(before, d.text);
mic.classList.toggle("on", d.state === "listening");
mic.classList.toggle("wait", d.state !== "listening");
mic.title = d.state === "listening" ? "Stop dictating" : "Dictate";
field.classList.toggle("listening", d.state !== "asking");
} else {
if (before !== null) work.value = d.state === "done" ? joined(before, d.text) : before;
before = null; taking = false;
mic.classList.remove("on", "wait"); mic.title = "Dictate"; field.classList.remove("listening");
if (d.error) note.textContent = d.error;
keepSoon();
}
sync();
});
}
const sureRow = el("div", "sure");
if (!problem) {
const f = el("div"), l = el("div", "label");
l.append(el("b", null, "How sure are you?"));
SURE.forEach(([,, name], i) => {
const b = el("button", null, name); b.type = "button";
b.onclick = () => { if (!closed) setSure(i); };
sureRow.append(b);
});
f.append(l, sureRow); card.append(f);
}
function setSure(i) { sure = i; [...sureRow.children].forEach((x, j) => x.classList.toggle("on", j === i)); keepSoon(); }
const solved = el("div"); solved.hidden = true; card.append(solved);
const foot = el("div", "foot"), note = el("span", "note");
foot.append(note); card.append(foot);
const button = (text, go, fn) => { const b = el("button", "btn" + (go ? " go" : ""), text); b.type = "button"; b.onclick = fn; foot.append(b); return b; };
const MATH = {delimiters: [{left: "$$", right: "$$", display: true}, {left: "\\[", right: "\\]", display: true},
{left: "$", right: "$", display: false}, {left: "\\(", right: "\\)", display: false}], throwOnError: false};
const typeset = n => { if (window.renderMathInElement) renderMathInElement(n, MATH); };
const keyName = () => tf ? OPTS[keyAt] : String.fromCharCode(65 + keyAt);
const plain = s => s.trim().toLowerCase().replace(/\s+/g, " ").replace(/[.!]$/, "");
function reveal(lines) {
if (graded) rows.forEach((r, i) => {
if (i === keyAt) { r.classList.add("right"); r.mark.className = "mark ok"; r.mark.textContent = "✓"; }
else if (i === pick) { r.classList.add("wrong"); r.mark.className = "mark no"; r.mark.textContent = "✗"; }
});
const why = el("div", "why"), head = (name, mark) => { const h = el("div", "label"); h.append(el("b", null, name), el("span", mark ? "mark ok" : null, mark ? "✓" : "")); return h; };
if (keyed && !graded) why.append(head("The answer", TYPE === "fill" && ans && plain(ans.value) === plain(KEY)), kept(TYPE === "code" ? fenced(KEY, DATA.language) : KEY));
if (keyed && DATA.explanation) why.append(head("Why"), kept(DATA.explanation));
if (why.children.length) { keyBox.append(why); keyBox.hidden = false; typeset(why); }
if (problem && DATA.solution && lines.some(l => /^Status: (I think I've solved it|gave up)$/.test(l))) {
const d = el("details", "sol"); d.open = true;
d.append(el("summary", null, "Model solution"), kept(DATA.solution));
solved.append(d); solved.hidden = false; typeset(d);
}
}
const OWN = new Map([["I don't know", "I don't know"], ["(in my thinking)", "(in my thinking)"], ["not given", "not given"],
["I think I've solved it", "I think I've solved it"], ["gave up", "gave up"], ...(tf ? OPTS.map((o, i) => [o, SHOWN[i]]) : []),
...SURE.map(([name, n, shown]) => [name + " (" + n + "%)", shown + " (" + n + "%)"])]);
const said = l => { const v = l.replace(/^[^:]+: /, ""); return /^\s*\n?`{3}/.test(v) ? "your code" : OWN.get(v) || v.split("\n").filter(Boolean)[0] || v; };
function close(lines, here) {
closed = true; card.classList.add("done"); work.readOnly = true;
if (typeof T.keep === "function") T.keep(here ? JSON.stringify({pick, sure, work: work.value, ans: ans ? ans.value : "", sent: lines}) : "");
if (work.value.trim()) { const k = kept(work.value); work.hidden = true; wrap.append(k); typeset(k); }
else field.hidden = true;
if (ans) { ans.readOnly = true; if (ans.value.trim()) { const k = kept(TYPE === "code" ? fenced(ans.value, DATA.language) : ans.value); ans.hidden = true; abox.append(k); typeset(k); } }
if (mic) { if (taking) T.dictate(false); mic.disabled = true; }
card.querySelectorAll("button").forEach(b => b.disabled = true);
reveal(lines);
const s = el("div", "sent");
s.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M20 6 9 17l-5-5"/></svg>';
s.append(el("span", null, (here ? inThread ? "Answered here, not sent" : "Answered" : "Sent") + " · " + lines.filter(l => !/^Result: /.test(l)).map(said).join(" · ")));
foot.replaceWith(s); typeset(s);
}
const goOn = () => { note.textContent = sends === 1 ? "Sent · keep going" : "Sent {n} times · keep going".replace("{n}", sends); };
function send(lines, done) {
const text = [HEAD, ...lines, "Working: " + (work.value.trim() || "(none)")].join("\n");
if (!inThread || !T.send(text)) {
if (done && (keyed || (problem && !inThread))) { close(lines, true); return; }
note.textContent = inThread ? "Couldn't send: copy your working into the composer." : "Answer it in a session";
return;
}
if (done) { close(lines, false); return; }
sends++; work.value = ""; before = taking ? "" : null; keepSoon();
goOn(); sync();
}
const sureLine = () => "Confidence: " + (sure === null ? "not given" : SURE[sure][0] + " (" + SURE[sure][1] + "%)");
const result = i => "Result: " + (i === keyAt ? "right" : (i === null ? "don't know" : "wrong") + " (key: " + keyName() + ")");
function answer() {
if (choice) return "Answer: " + (tf ? OPTS[pick] : String.fromCharCode(65 + pick) + ". " + OPTS[pick]);
if (!typed) return "Answer: (in my thinking)";
const v = ans.value.replace(/\s+$/, "");
return "Answer: " + (TYPE === "code" ? fenced(v, DATA.language) : v.trim());
}
let main;
if (problem) {
button("Hint", false, () => send(["Asking for: a hint"], false));
button("Send working", false, () => send(["Status: still working"], false));
button("Give up", false, () => send(["Status: gave up"], true));
main = button("Solved", true, () => send(["Status: I think I've solved it"], true));
} else {
button("I don't know", false, () => send(["Answer: I don't know", ...(graded ? [result(null)] : [])], true));
main = button(choice ? "Answer" : "Send", true, () => send([answer(), ...(graded ? [result(pick)] : []), sureLine()], true));
}
main.append(el("kbd", null, mac ? "⌘↩" : "Ctrl+Enter"));
function sync() { if (!closed) main.disabled = choice ? pick === null : typed ? !ans.value.trim() : !problem && !work.value.trim(); }
let keeping = null;
const draft = () => JSON.stringify({pick, sure, work: taking && before !== null ? before : work.value, ...(ans ? {ans: ans.value} : {})});
const keepNow = () => { keeping = null; if (!closed && typeof T.keep === "function") T.keep(pick === null && sure === null && !work.value && !(ans && ans.value) ? "" : draft()); };
const keepSoon = () => { if (keeping === null) keeping = setTimeout(keepNow, 250); };
work.oninput = () => { sync(); keepSoon(); }; if (ans) ans.oninput = work.oninput; sync();
(function restore() {
const sent = (Array.isArray(T.replies) ? T.replies : []).filter(r => typeof r === "string" && r.split("\n")[0] === HEAD);
const last = sent.find(r => /\nStatus: (I think I've solved it|gave up)\n/.test(r) || /\nAnswer: /.test(r)) || null;
let d = null;
if (!last) {
if (sent.length) { sends = sent.length; goOn(); }
try { d = typeof T.kept === "string" && T.kept ? JSON.parse(T.kept) : null; } catch (_) {}
if (!d || typeof d !== "object") return;
if (choice && Number.isInteger(d.pick)) choose(d.pick);
if (!problem && Number.isInteger(d.sure) && d.sure >= 0 && d.sure < SURE.length) setSure(d.sure);
if (typeof d.work === "string") work.value = d.work;
if (ans && typeof d.ans === "string") ans.value = d.ans;
sync();
if (Array.isArray(d.sent) && d.sent.every(l => typeof l === "string")) close(d.sent, true);
return;
}
const at = last.indexOf("\nWorking: "), body = at < 0 ? last : last.slice(0, at);
const thought = at < 0 ? "" : last.slice(at + 10);
const lines = [];
for (const l of body.split("\n").slice(1)) {
if (/^(Answer|Result|Confidence|Status|Asking for): /.test(l) || !lines.length) lines.push(l);
else lines[lines.length - 1] += "\n" + l;
}
for (const l of lines) {
let m;
if (choice && (m = l.match(tf ? /^Answer: (True|False)$/ : /^Answer: ([A-Z])\. /))) choose(tf ? OPTS.indexOf(m[1]) : m[1].charCodeAt(0) - 65);
if (ans && l.startsWith("Answer: ") && l !== "Answer: I don't know") { const v = l.slice(8); m = v.match(/^\n?(`{3,})[^\n]*\n([\s\S]*)\n\1$/); ans.value = m ? m[2] : v; }
if ((m = l.match(/^Confidence: (.+) \(\d+%\)$/))) { const i = SURE.findIndex(([n]) => n === m[1]); if (i >= 0) setSure(i); }
}
work.value = thought === "(none)" ? "" : thought;
close(lines, false);
})();
document.addEventListener("keydown", e => {
if (closed) return;
if ((e.metaKey || e.ctrlKey) && e.key === "Enter") { if (!main.disabled) { e.preventDefault(); main.click(); } return; }
if (!choice || e.target === work || (ans && e.target === ans) || e.metaKey || e.ctrlKey || e.altKey) return;
const k = e.key.toUpperCase();
const i = tf ? (k === SHOWN[0].charAt(0) || k === "1" ? 0 : k === SHOWN[1].charAt(0) || k === "2" ? 1 : -1) : /^[1-9]$/.test(k) ? +k - 1 : k.length === 1 ? k.charCodeAt(0) - 65 : -1;
if (i >= 0 && i < rows.length) { e.preventDefault(); choose(i); rows[i].focus(); }
});
window.addEventListener("load", () => typeset(card));
</script></body></html>

```

"""###
}
