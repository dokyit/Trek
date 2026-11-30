// Links and images whose destination is a local path with spaces, read whole, as the Mac's
// transcript reads them (vendor/gpui-base/src/text/format/lenient_links.rs). CommonMark ends a
// bare destination at its first space, so `![toys](/Users/me/Mobile Documents/com~apple~CloudDocs/
// A wood (shipped).png)` was text, with `~apple~` struck through. A destination that is an absolute
// path (`/…`, `~/…`, `file://…`, `C:\…`) runs to the `)` that closes it on its line, nested
// parentheses and all; a quoted title at its end stays a title.

function isLocalPath(s) {
  return (s.startsWith('/') && !s.startsWith('//')) || s.startsWith('~/') || s.startsWith('file://') || /^[A-Za-z]:[\\/]/.test(s);
}

/** For `rest`, the text just after a link's `](`: `{ dest, title, end }` (end just past the
 * closing `)`) when its destination is a local path with whitespace in it, else null. */
export function lenientDestination(rest) {
  const start = rest.length - rest.replace(/^[ \t]+/, '').length;
  const body = rest.slice(start);
  if (!isLocalPath(body)) return null;
  let depth = 0;
  let close = -1;
  for (let i = 0; i < body.length; i++) {
    const c = body[i];
    if (c === '\n' || c === '\r') return null;
    if (c === '\\') { i++; continue; }
    if (c === '(') depth++;
    else if (c === ')') {
      if (depth === 0) { close = i; break; }
      depth--;
    }
  }
  if (close < 0) return null;
  const inner = body.slice(0, close).replace(/[ \t]+$/, '');
  let dest = inner;
  let title = null;
  const t = /[ \t]+("([^"]*)"|'([^']*)')$/.exec(inner);
  if (t) {
    dest = inner.slice(0, t.index);
    title = t[2] ?? t[3];
  }
  dest = dest.replace(/[ \t]+$/, '');
  if (!/[ \t]/.test(dest) || /[<>]/.test(dest)) return null;
  return { dest, title, end: start + close + 1 };
}

/** marked's inline extension for them: runs before marked's own links, never inside code. */
export const lenientLinks = {
  name: 'lenientLink',
  level: 'inline',
  start(src) {
    const at = src.search(/!?\[/);
    return at < 0 ? undefined : at;
  },
  tokenizer(src) {
    const m = /^(!?)\[((?:[^[\]\n\\]|\\.)*)\]\(/.exec(src);
    if (!m) return undefined;
    const found = lenientDestination(src.slice(m[0].length));
    if (!found) return undefined;
    const raw = src.slice(0, m[0].length + found.end);
    const image = m[1] === '!';
    return {
      type: image ? 'image' : 'link',
      raw,
      href: found.dest,
      title: found.title,
      text: m[2],
      tokens: this.lexer.inlineTokens(m[2]),
    };
  },
};
