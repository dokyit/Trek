#!/usr/bin/env node
// Serve site/ on this machine as Cloudflare Pages serves it: the files as they are, with the
// headers `site/_headers` gives each path (its rules in order, a value set twice joined with a
// comma, `! Name` taking one away), so the security policy a page meets here is the one it meets
// at trekdesktop.com. The addresses `site/_routes.json` names go through `site/_worker.js` first,
// as Pages runs it (an iPhone gets "Get Trek for iPhone" at /remote/), and the files Pages keeps to
// itself (`_headers`, `_worker.js`, …) aren't served. For the web remote while it's worked on or
// checked:
//
//   node script/site/serve.mjs [port] [root]    # http://localhost:8080/remote/ (root: another copy of site/)
//   TREK_WEB_REMOTE_PAGE=http://localhost:8080/remote/ <Trek>   # Trek lets that page in
//
// `headersFor` is exported for the tests (script/site/test/).

import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import { existsSync, readFileSync } from 'node:fs';
import { extname, join, normalize, resolve, dirname } from 'node:path';
import { Readable } from 'node:stream';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
export const ROOT = resolve(here, '../../site');

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.webp': 'image/webp',
  '.jpg': 'image/jpeg',
  '.avif': 'image/avif',
  '.mp4': 'video/mp4',
  '.woff2': 'font/woff2',
  '.txt': 'text/plain; charset=utf-8',
  '.md': 'text/markdown; charset=utf-8',
};

/** `_headers` as rules: `[{ pattern: RegExp, set: [[name, value]], detach: [name] }]`, in order. */
export function parseHeaders(text) {
  const rules = [];
  let rule = null;
  for (const raw of text.split(/\r?\n/)) {
    if (!raw.trim() || raw.trim().startsWith('#')) continue;
    if (!/^\s/.test(raw)) {
      const glob = raw.trim();
      const pattern = new RegExp(`^${glob.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*')}$`);
      rule = { glob, pattern, lines: [] };
      rules.push(rule);
      continue;
    }
    if (!rule) continue;
    const line = raw.trim();
    if (line.startsWith('!')) rule.lines.push({ detach: line.slice(1).trim().toLowerCase() });
    else {
      const colon = line.indexOf(':');
      if (colon > 0) rule.lines.push({ name: line.slice(0, colon).trim(), value: line.slice(colon + 1).trim() });
    }
  }
  return rules;
}

/** The headers a path is served with, as Cloudflare Pages works them out. */
export function headersFor(rules, path) {
  const out = new Map();
  for (const rule of rules) {
    if (!rule.pattern.test(path)) continue;
    for (const line of rule.lines) {
      if (line.detach) {
        out.delete(line.detach);
        continue;
      }
      const key = line.name.toLowerCase();
      const had = out.get(key);
      out.set(key, had ? { name: had.name, value: `${had.value}, ${line.value}` } : { name: line.name, value: line.value });
    }
  }
  return Object.fromEntries([...out.values()].map((h) => [h.name, h.value]));
}

/** Files Pages reads and never serves. */
const PAGES_OWN = new Set(['/_headers', '/_redirects', '/_routes.json', '/_worker.js']);

/** Whether `_routes.json` sends a path to the worker: an `include` that matches, no `exclude`. */
export function routed(routes, path) {
  const match = (glob) => new RegExp(`^${glob.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*')}$`).test(path);
  return (routes?.include || []).some(match) && !(routes?.exclude || []).some(match);
}

/** Over plain http on this computer, two of the live site's headers would break the page in
 * Safari and Trek's own Browser (WebKit sends the stylesheet's request to https://localhost,
 * where nothing answers; Chrome leaves localhost alone): they are left off here. */
function forLocalhost(headers) {
  for (const name of Object.keys(headers)) {
    const key = name.toLowerCase();
    if (key === 'strict-transport-security') delete headers[name];
    else if (key === 'content-security-policy') headers[name] = headers[name].replace(/;?\s*upgrade-insecure-requests/, '');
  }
  return headers;
}

/** A file as Pages' `env.ASSETS` answers a worker: with the headers `_headers` gives it. */
async function asset(root, rules, request) {
  const path = decodeURIComponent(new URL(request.url).pathname);
  let file = normalize(join(root, path));
  try {
    if (!file.startsWith(root) || PAGES_OWN.has(path)) throw new Error('not served');
    if ((await stat(file)).isDirectory()) {
      if (!path.endsWith('/')) return new Response(null, { status: 308, headers: { Location: `${path}/` } });
      file = join(file, 'index.html');
    }
    const body = request.method === 'HEAD' ? null : await readFile(file);
    return new Response(body, { status: 200, headers: { 'Content-Type': TYPES[extname(file)] || 'application/octet-stream', ...headersFor(rules, path) } });
  } catch {
    return new Response('Not found', { status: 404, headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
  }
}

export function serve(port = 8080, root = ROOT) {
  const rules = parseHeaders(readFileSync(join(root, '_headers'), 'utf8'));
  const routes = existsSync(join(root, '_routes.json')) ? JSON.parse(readFileSync(join(root, '_routes.json'), 'utf8')) : null;
  const worker = existsSync(join(root, '_worker.js')) ? import(pathToFileURL(join(root, '_worker.js')).href).then((m) => m.default) : null;
  const server = createServer(async (req, res) => {
    const url = new URL(req.url, 'http://localhost');
    let path = decodeURIComponent(url.pathname);
    let file = normalize(join(root, path));
    if (!file.startsWith(root)) {
      res.writeHead(403).end();
      return;
    }
    if (PAGES_OWN.has(path)) {
      res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' }).end('Not found');
      return;
    }
    if (worker && routed(routes, path)) {
      const request = new Request(new URL(req.url, `http://${req.headers.host || 'localhost'}`), { method: req.method, headers: Object.entries(req.headers).filter(([, v]) => typeof v === 'string') });
      const got = await (await worker).fetch(request, { ASSETS: { fetch: (r) => asset(root, rules, r instanceof Request ? r : new Request(r)) } });
      res.writeHead(got.status, forLocalhost(Object.fromEntries(got.headers)));
      if (got.body && req.method !== 'HEAD') Readable.fromWeb(got.body).pipe(res);
      else res.end();
      return;
    }
    try {
      let info = await stat(file);
      if (info.isDirectory()) {
        if (!path.endsWith('/')) {
          res.writeHead(308, { Location: `${path}/${url.search}` }).end();
          return;
        }
        file = join(file, 'index.html');
        info = await stat(file);
      }
      const body = await readFile(file);
      const headers = forLocalhost(headersFor(rules, path));
      const type = { 'Content-Type': TYPES[extname(file)] || 'application/octet-stream', 'Accept-Ranges': 'bytes', ...headers };
      // A part of the file, when that's what was asked for: Safari and Trek's Browser play a video
      // only from a server that answers ranges.
      const range = /^bytes=(\d*)-(\d*)$/.exec(req.headers.range || '');
      if (range && (range[1] || range[2])) {
        const size = body.length;
        const start = range[1] ? Number(range[1]) : Math.max(size - Number(range[2]), 0);
        const end = range[1] && range[2] ? Math.min(Number(range[2]), size - 1) : size - 1;
        if (start > end || start >= size) {
          res.writeHead(416, { 'Content-Range': `bytes */${size}` }).end();
          return;
        }
        res.writeHead(206, { ...type, 'Content-Range': `bytes ${start}-${end}/${size}`, 'Content-Length': end - start + 1 });
        res.end(body.subarray(start, end + 1));
        return;
      }
      res.writeHead(200, type);
      res.end(body);
    } catch {
      res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' }).end('Not found');
    }
  });
  return new Promise((ok) => server.listen(port, '127.0.0.1', () => ok(server)));
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  // An optional second argument serves another copy of the site, such as a design variant.
  const port = Number(process.argv[2] || process.env.PORT || 8080);
  const root = process.argv[3] ? resolve(process.argv[3]) : ROOT;
  serve(port, root).then(() => console.log(`${root} at http://localhost:${port}/ (the web remote: http://localhost:${port}/remote/)`));
}
