// Runs the question card's script (`study_card.html` with its words in, `card_page`: its path the
// first argument) in node with a tiny stand-in DOM and checks what the learner sees: an answer sent before is shown as it was
// sent, read-only; dictation fills the thinking box as it's heard; answering keeps it all.
// `study::tests::the_card_keeps_its_answer_and_takes_dictation` runs it.
const fs = require('fs');
const vm = require('vm');
const assert = require('assert');
const html = fs.readFileSync(process.argv[2], 'utf8');
const script = html.slice(html.lastIndexOf('<script>') + 8, html.lastIndexOf('</script>'));

class El {
  constructor(tag) {
    Object.assign(this, { tag, children: [], className: '', textContent: '', style: {}, disabled: false, value: '', readOnly: false, parent: null });
    const has = () => this.className.split(' ').filter(Boolean);
    this.classList = {
      add: (...c) => { this.className = [...new Set([...has(), ...c])].join(' '); },
      remove: (...c) => { this.className = has().filter((x) => !c.includes(x)).join(' '); },
      toggle: (c, on) => (on ? this.classList.add(c) : this.classList.remove(c)),
      contains: (c) => has().includes(c),
    };
  }
  append(...k) { k.forEach((x) => { x.parent = this; this.children.push(x); }); }
  replaceWith(x) { const p = this.parent; p.children[p.children.indexOf(this)] = x; x.parent = p; }
  setAttribute() {}
  set innerHTML(_) {}
  get scrollHeight() { return 80; }
  focus() {}
  all(pred, out = []) { this.children.forEach((c) => { if (pred(c)) out.push(c); c.all(pred, out); }); return out; }
  querySelectorAll() { return this.all((e) => e.tag === 'button'); }
  text() { return this.textContent + this.children.map((c) => c.text()).join(''); }
}

// `over`: what the page's `trek` has instead (`{ inThread: false }`: a page of its own, as a
// book's chapter is; `{ send: undefined }`: a page with no `trek.send` at all).
function run(data, replies, kept = null, over = {}) {
  const card = new El('div');
  const listeners = {}, sent = [], dictated = [], keeps = [], timers = [];
  const window = {
    trek: { send: (t) => (sent.push(t), true), copy: () => true, replies, canDictate: true, inThread: true, dictate: (on) => (dictated.push(on), true),
      kept, keep: (t) => (keeps.push(t), true), ...over },
    addEventListener: (t, f) => { (listeners[t] = listeners[t] || []).push(f); },
  };
  const keys = [];
  const document = {
    createElement: (t) => new El(t),
    createTextNode: (t) => Object.assign(new El('#text'), { textContent: t }),
    getElementById: () => card,
    addEventListener: (t, f) => { if (t === 'keydown') keys.push(f); },
  };
  vm.runInContext(script.replace('__DATA__', JSON.stringify(data)), vm.createContext({ window, document, navigator: { platform: 'MacIntel' }, setTimeout: (f) => timers.push(f) }));
  const cls = (c) => (e) => e.classList.contains(c);
  return {
    card, sent, dictated, keeps,
    // Run what the card put off (its debounced `trek.keep`).
    tick: () => { while (timers.length) timers.shift()(); },
    hear: (detail) => (listeners.trekdictation || []).forEach((f) => f({ detail })),
    box: card.all((e) => e.tag === 'textarea')[0],
    mic: card.all(cls('mic'))[0],
    options: card.all(cls('opt')),
    sure: card.all((e) => e.parent && e.parent.classList.contains('sure')),
    main: card.all(cls('go'))[0],
    line: () => (card.all(cls('sent'))[0] || { text: () => null }).text(),
    note: () => card.all(cls('note'))[0].textContent,
    kept: () => card.all(cls('kept'))[0],
    // A key pressed outside the text boxes.
    press: (key) => keys.forEach((f) => f({ key, target: null, preventDefault() {} })),
    click: (name) => card.all((e) => e.tag === 'button' && e.textContent === name)[0].onclick(),
    marks: () => card.all(cls('opt')).map((o) => [o.classList.contains('right') ? 'right' : o.classList.contains('wrong') ? 'wrong' : '', o.mark.textContent]),
    why: () => (card.all(cls('why'))[0] || { text: () => null }).text(),
    solution: () => card.all((e) => e.tag === 'details')[0],
    ans: card.all(cls('ans'))[0],
  };
}
const on = (list) => list.map((e) => e.classList.contains('on'));

const question = { kind: 'question', step: '', prompt: 'What sets growth?', options: ['a', 'b', 'Population growth $\\bar n$', 'd'], targets: [] };
const answer = "Question\nAnswer: C. Population growth $\\bar n$\nConfidence: Unsure (45%)\nWorking: I honestly\ndon't remember";

// Answered before: the choice, how sure and the thinking stay, read-only, with what was sent.
let c = run(question, ['typed in the composer', answer]);
assert.ok(c.card.classList.contains('done'));
assert.deepStrictEqual(on(c.options), [false, false, true, false]);
assert.deepStrictEqual(on(c.sure), [false, true, false, false]);
assert.strictEqual(c.box.value, "I honestly\ndon't remember");
assert.ok(c.box.readOnly && c.mic.disabled);
// Kept as it reads, not as a box: the lines as one paragraph, the box hidden.
assert.ok(c.box.hidden);
assert.strictEqual(c.kept().text(), "I honestlydon't remember");
assert.deepStrictEqual(c.kept().children.map((e) => e.tag), ['p']);
assert.deepStrictEqual(c.kept().children[0].children.map((e) => e.tag), ['#text', 'br', '#text']);
assert.strictEqual(c.line(), 'Sent · C. Population growth $\\bar n$ · Unsure (45%)');
// "I don't know": closed, nothing chosen.
c = run(question, ["Question\nAnswer: I don't know\nWorking: (none)"]);
assert.ok(c.card.classList.contains('done'));
assert.deepStrictEqual(on(c.options), [false, false, false, false]);
assert.strictEqual(c.box.value, '');
assert.ok(!c.kept(), 'nothing written, nothing kept');
assert.ok(c.box.parent.parent.hidden, 'and no empty box');
// Another card's answer (another head) isn't this one's.
c = run(question, [answer.replace('Question', 'Check · Step 1 of 4')]);
assert.ok(!c.card.classList.contains('done'));

// Dictation: what's heard so far shows after what was typed, is revised, and stays when done.
c = run(question, []);
assert.ok(c.mic && !c.mic.disabled);
c.box.value = 'I think';
c.mic.onclick();
assert.deepStrictEqual(c.dictated, [true]);
c.hear({ state: 'asking', text: '' });
c.hear({ state: 'listening', text: 'it is' });
assert.strictEqual(c.box.value, 'I think it is');
assert.ok(c.mic.classList.contains('on'));
c.hear({ state: 'listening', text: 'it is population' });
assert.strictEqual(c.box.value, 'I think it is population');
c.mic.onclick();
assert.deepStrictEqual(c.dictated, [true, false], 'the mic again ends the take');
c.hear({ state: 'finishing', text: 'it is population' });
c.hear({ state: 'done', text: 'it is population growth' });
assert.strictEqual(c.box.value, 'I think it is population growth');
assert.ok(!c.mic.classList.contains('on'));
// A take that ends with nothing leaves the box as it was, and says why.
c.hear({ state: 'asking' });
c.hear({ state: 'idle', error: 'Nothing heard.' });
assert.strictEqual(c.box.value, 'I think it is population growth');
assert.strictEqual(c.note(), 'Nothing heard.');

// Answering sends it all and keeps it on the card.
c.options[2].onclick();
c.sure[1].onclick();
c.main.onclick();
assert.deepStrictEqual(c.sent, ['Question\nAnswer: C. Population growth $\\bar n$\nConfidence: Unsure (45%)\nWorking: I think it is population growth']);
assert.ok(c.card.classList.contains('done') && c.box.readOnly && c.box.hidden);
assert.strictEqual(c.kept().text(), 'I think it is population growth');
assert.deepStrictEqual(on(c.options), [false, false, true, false]);
assert.deepStrictEqual(on(c.sure), [false, true, false, false]);
assert.strictEqual(c.box.value, 'I think it is population growth');
// Heard after it closed: nothing changes.
c.hear({ state: 'done', text: 'late' });
assert.strictEqual(c.box.value, 'I think it is population growth');

// Maths and Markdown in the thinking: the maths stays text, whole and with its delimiters, for
// KaTeX to set (a `*` or `_` in it is never emphasis); bold, italic, code and lists are elements.
const thinking = 'So $f(x)=x^2$ and **not** $a_1 * b_2$, `x*y` _maybe_\n\n- first $$\\int_0^1 f$$\n- second *step*\n1. one';
c = run(question, [`Question\nAnswer: I don't know\nWorking: ${thinking}`]);
const k = c.kept();
const tags = (e) => e.children.map((x) => x.tag);
assert.deepStrictEqual(tags(k), ['p', 'ul', 'ol']);
const [p, ul, ol] = k.children;
assert.deepStrictEqual(tags(p), ['#text', '#text', '#text', 'strong', '#text', '#text', '#text', 'code', '#text', 'em']);
assert.deepStrictEqual(p.children.filter((e) => e.tag === '#text').map((e) => e.textContent),
  ['So ', '$f(x)=x^2$', ' and ', ' ', '$a_1 * b_2$', ', ', ' ']);
assert.strictEqual(p.children[3].text(), 'not');
assert.strictEqual(p.children[7].text(), 'x*y');
assert.strictEqual(p.children[9].text(), 'maybe');
assert.deepStrictEqual(ul.children.map((li) => li.text()), ['first $$\\int_0^1 f$$', 'second step']);
assert.deepStrictEqual(tags(ul.children[1]), ['#text', 'em']);
assert.deepStrictEqual(ol.children.map((li) => li.text()), ['one']);
// Nothing of it is ever HTML: markup typed in it is text.
c = run(question, ['Question\nAnswer: I don\'t know\nWorking: <img src=x onerror=alert(1)>']);
assert.strictEqual(c.kept().text(), '<img src=x onerror=alert(1)>');

// The question and its options read as written, Markdown set (a tutor's `**minimum**` is bold,
// not asterisks), a code block kept as code, the maths left for KaTeX.
const marked = { kind: 'question', step: '', prompt: 'What is the **minimum** of $f(x)$?\n```\nlet r = f [3; -1]\n```', options: ['`2`', 'the *least* $f(x)$'], targets: [] };
c = run(marked, []);
const q = c.card.all((e) => e.classList.contains('q'))[0];
assert.deepStrictEqual(tags(q), ['p', 'pre']);
assert.deepStrictEqual(tags(q.children[0]), ['#text', 'strong', '#text', '#text', '#text']);
assert.strictEqual(q.children[0].text(), 'What is the minimum of $f(x)$?');
assert.strictEqual(q.children[1].text(), 'let r = f [3; -1]');
assert.strictEqual(c.options[0].text(), 'A2');
assert.deepStrictEqual(tags(c.options[1].children[1]), ['#text', 'em', '#text', '#text']);

// A problem stays open for more working until it's solved.
const problem = { kind: 'problem', step: '', prompt: 'x', options: [], targets: ['c2'] };
c = run(problem, ['Problem [c2]\nStatus: still working\nWorking: abc']);
assert.ok(!c.card.classList.contains('done'));
assert.strictEqual(c.note(), 'Sent · keep going');
c = run(problem, ['Problem [c2]\nStatus: still working\nWorking: abc', "Problem [c2]\nStatus: I think I've solved it\nWorking: got it"]);
assert.ok(c.card.classList.contains('done'));
assert.strictEqual(c.box.value, 'got it');

// What's chosen and typed is handed to Trek as it changes, and a card drawn again before it was
// answered (its page let go while it was scrolled away) opens with it all still there.
c = run(question, []);
c.options[1].onclick();
c.sure[3].onclick();
c.box.value = 'half a thought, $x^2$';
c.box.oninput();
c.tick();
assert.strictEqual(c.keeps.length, 1, 'one keep for a burst of changes');
const draft = c.keeps[0];
assert.deepStrictEqual(JSON.parse(draft), { pick: 1, sure: 3, work: 'half a thought, $x^2$' });
c = run(question, [], draft);
assert.ok(!c.card.classList.contains('done'));
assert.deepStrictEqual(on(c.options), [false, true, false, false]);
assert.deepStrictEqual(on(c.sure), [false, false, false, true]);
assert.strictEqual(c.box.value, 'half a thought, $x^2$');
assert.ok(!c.main.disabled && !c.box.readOnly, 'still theirs to finish');
// Answered: nothing is kept any longer, and the answer wins over an old draft.
c.main.onclick();
assert.strictEqual(c.keeps[c.keeps.length - 1], '');
c = run(question, [answer], draft);
assert.deepStrictEqual(on(c.options), [false, false, true, false]);
assert.strictEqual(c.box.value, "I honestly\ndon't remember");
// A draft that isn't one (another page's text, a pick out of range) changes nothing.
c = run(question, [], 'not json');
assert.strictEqual(c.box.value, '');
c = run(question, [], JSON.stringify({ pick: 9, sure: 'x', work: 5 }));
assert.deepStrictEqual(on(c.options), [false, false, false, false]);
assert.strictEqual(c.box.value, '');
// A problem's working sent in pieces: the box empties, and so does what's kept.
c = run(problem, [], JSON.stringify({ pick: null, sure: null, work: 'so far' }));
assert.strictEqual(c.box.value, 'so far');
c.card.all((e) => e.tag === 'button' && e.textContent === 'Send working')[0].onclick();
c.tick();
assert.strictEqual(c.keeps[c.keeps.length - 1], '');
// Ember means only "needs you" and Send: nothing on the card is drawn in the accent.
assert.ok(!html.includes('--trek-accent'), 'no accent on the card');

// A keyed choice is graded on the card as it's sent: the pick right, the key marked, why.
const quiz = { kind: 'quiz', step: 'Question 1 of 5', prompt: 'Which?', options: ['a', 'b', 'c'], targets: [], type: 'choice', answer: 'B', explanation: 'Because **b**.', difficulty: 'medium', source: 'like 2024 Q3' };
c = run(quiz, []);
assert.ok(c.card.text().includes('like 2024 Q3') && c.card.text().includes('Medium'));
c.options[1].onclick();
c.sure[3].onclick();
c.main.onclick();
assert.deepStrictEqual(c.sent, ['Quiz · Question 1 of 5 · Medium\nAnswer: B. b\nResult: right\nConfidence: Sure (95%)\nWorking: (none)']);
assert.deepStrictEqual(c.marks(), [['', ''], ['right', '✓'], ['', '']]);
assert.strictEqual(c.why(), 'WhyBecause b.');
assert.strictEqual(c.line(), 'Sent · B. b · Sure (95%)');
// Wrong: the pick crossed, the key ticked, and the key in the result.
c = run(quiz, []);
c.options[0].onclick();
c.main.onclick();
assert.ok(c.sent[0].includes('\nAnswer: A. a\nResult: wrong (key: B)\nConfidence: not given\n'), c.sent[0]);
assert.deepStrictEqual(c.marks(), [['wrong', '✗'], ['right', '✓'], ['', '']]);
// "I don't know" on a keyed card: the key shown, counted as not known.
c = run(quiz, []);
c.click("I don't know");
assert.ok(c.sent[0].includes("\nAnswer: I don't know\nResult: don't know (key: B)\n"), c.sent[0]);
assert.deepStrictEqual(c.marks(), [['', ''], ['right', '✓'], ['', '']]);
// Drawn again later: graded as it was.
c = run(quiz, ['Quiz · Question 1 of 5 · Medium\nAnswer: A. a\nResult: wrong (key: B)\nConfidence: Unsure (45%)\nWorking: mixed them up']);
assert.ok(c.card.classList.contains('done'));
assert.deepStrictEqual(c.marks(), [['wrong', '✗'], ['right', '✓'], ['', '']]);
assert.deepStrictEqual(on(c.sure), [false, true, false, false]);
assert.strictEqual(c.why(), 'WhyBecause b.');
// No key, no grading: nothing marked, no result line.
c = run({ ...quiz, answer: '' }, []);
c.options[0].onclick();
c.main.onclick();
assert.ok(!c.sent[0].includes('Result'));
assert.deepStrictEqual(c.marks(), [['', ''], ['', ''], ['', '']]);
assert.strictEqual(c.why(), null);

// True or false: two options keyed T and F, picked by those keys too.
const tf = { kind: 'quiz', step: 'Question 2 of 5', prompt: 'Softmax rows sum to 1.', options: ['True', 'False'], targets: [], type: 'truefalse', answer: 'false', explanation: '', difficulty: '' };
c = run(tf, []);
assert.deepStrictEqual(c.options.map((o) => o.children[0].textContent), ['T', 'F']);
c.press('f');
assert.deepStrictEqual(on(c.options), [false, true]);
c.press('T');
assert.deepStrictEqual(on(c.options), [true, false]);
c.main.onclick();
assert.strictEqual(c.sent[0], 'Quiz · Question 2 of 5\nAnswer: True\nResult: wrong (key: False)\nConfidence: not given\nWorking: (none)');
assert.deepStrictEqual(c.marks(), [['wrong', '✗'], ['right', '✓']]);
c = run(tf, [c.sent[0]]);
assert.deepStrictEqual(on(c.options), [true, false]);
assert.ok(c.card.classList.contains('done'));

// A blank to fill: a line of its own; the answer sent as typed, the key shown after.
const fill = { kind: 'quiz', step: '', prompt: 'A softmax row sums to ____.', options: [], targets: [], type: 'fill', answer: '1', explanation: 'Normalised.' };
c = run(fill, []);
assert.strictEqual(c.ans.tag, 'input');
assert.ok(c.main.disabled);
c.ans.value = ' 1 ';
c.ans.oninput();
assert.ok(!c.main.disabled);
c.main.onclick();
assert.strictEqual(c.sent[0], 'Quiz\nAnswer: 1\nConfidence: not given\nWorking: (none)');
assert.strictEqual(c.why(), 'The answer✓1WhyNormalised.');

// Code: a monospace box where Tab indents; sent as a code block, read back into the box.
const code = { kind: 'quiz', step: '', prompt: 'Write f.', options: [], targets: [], type: 'code', language: 'python', answer: 'def f():\n    return 1' };
c = run(code, []);
assert.ok(c.ans.classList.contains('code') && c.card.text().includes('python'));
c.ans.value = 'def f():';
c.ans.selectionStart = c.ans.selectionEnd = 8;
c.ans.value += '\n';
c.ans.selectionStart = c.ans.selectionEnd = 9;
c.ans.onkeydown({ key: 'Tab', preventDefault() {} });
assert.strictEqual(c.ans.value, 'def f():\n    ');
c.ans.value += 'return 2';
c.main.onclick();
const sentCode = 'Quiz\nAnswer: \n```python\ndef f():\n    return 2\n```\nConfidence: not given\nWorking: (none)';
assert.strictEqual(c.sent[0], sentCode);
assert.strictEqual(c.line(), 'Sent · your code · not given');
c = run(code, [sentCode]);
assert.strictEqual(c.ans.value, 'def f():\n    return 2');
assert.ok(c.card.classList.contains('done') && c.ans.hidden);

// A problem: give up shows the committed solution, and so does solving it; drawn again, too.
const solvable = { kind: 'problem', step: '', prompt: 'x', options: [], targets: ['c2'], solution: 'Do **this**.' };
c = run(solvable, []);
assert.ok(!c.solution());
c.box.value = 'stuck here';
c.click('Give up');
assert.deepStrictEqual(c.sent, ['Problem [c2]\nStatus: gave up\nWorking: stuck here']);
assert.ok(c.card.classList.contains('done') && c.solution().open);
assert.strictEqual(c.solution().text(), 'Model solutionDo this.');
c = run(solvable, ["Problem [c2]\nStatus: I think I've solved it\nWorking: got it"]);
assert.strictEqual(c.solution().text(), 'Model solutionDo this.');
c = run(solvable, ['Problem [c2]\nStatus: gave up\nWorking: stuck here']);
assert.ok(c.card.classList.contains('done') && c.solution());
// Working sent along the way shows no solution.
c = run(solvable, ['Problem [c2]\nStatus: still working\nWorking: abc']);
assert.ok(!c.card.classList.contains('done') && !c.solution());

// Off a thread (a book's page): a keyed question grades here, says nothing of sending, and opens
// answered when drawn again; an open one says to answer it in a session.
c = run(quiz, [], null, { send: undefined });
c.options[2].onclick();
c.main.onclick();
assert.deepStrictEqual(c.sent, []);
assert.ok(c.card.classList.contains('done'));
assert.deepStrictEqual(c.marks(), [['', ''], ['right', '✓'], ['wrong', '✗']]);
assert.strictEqual(c.line(), 'Answered · C. c · not given');
const answeredHere = c.keeps[c.keeps.length - 1];
assert.deepStrictEqual(JSON.parse(answeredHere).sent, ['Answer: C. c', 'Result: wrong (key: B)', 'Confidence: not given']);
c = run(quiz, [], answeredHere, { send: undefined });
assert.ok(c.card.classList.contains('done'));
assert.deepStrictEqual(c.marks(), [['', ''], ['right', '✓'], ['wrong', '✗']]);
c = run(question, [], null, { send: undefined });
c.options[0].onclick();
c.main.onclick();
assert.ok(!c.card.classList.contains('done'));
assert.strictEqual(c.note(), 'Answer it in a session');
c = run(solvable, [], null, { send: undefined });
c.click('Hint');
assert.strictEqual(c.note(), 'Answer it in a session');
c.click('Solved');
assert.ok(c.card.classList.contains('done') && c.solution());
// A book's chapter as Trek draws it: `trek.send` is there, but the page is in no thread. It
// grades here and says "Answered", never "Sent".
c = run(quiz, [], null, { inThread: false });
c.options[2].onclick();
c.main.onclick();
assert.deepStrictEqual(c.sent, []);
assert.ok(c.card.classList.contains('done'));
assert.strictEqual(c.line(), 'Answered · C. c · not given');
c = run(question, [], null, { inThread: false });
c.options[0].onclick();
c.main.onclick();
assert.deepStrictEqual(c.sent, []);
assert.strictEqual(c.note(), 'Answer it in a session');
// In a thread whose send didn't go: still graded, and it says it wasn't sent.
c = run(quiz, [], null, { send: () => false });
c.options[1].onclick();
c.main.onclick();
assert.strictEqual(c.line(), 'Answered here, not sent · B. b · not given');
c = run(question, [], null, { send: () => false });
c.options[0].onclick();
c.main.onclick();
assert.strictEqual(c.note(), "Couldn't send: copy your working into the composer.");
process.stdout.write('ok');
