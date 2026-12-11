// Cloudflare Pages runs this ("advanced mode") for the web remote's page alone: `_routes.json`
// sends it `/remote/` and `/remote/index.html`, and every other address is served as a plain file,
// with `_headers` and `_redirects`, as before.
//
// The web remote is for Android phones (and a computer's browser) until Trek is on Google Play;
// an iPhone or iPad has Trek's own app. So a browser that says it's an iPhone, iPad or iPod gets
// "Get Trek for iPhone" (`remote/iphone/`) at this address instead of the remote. A nudge, not a
// lock: the page checks again (`remote/js/platform.js`), which also catches an iPad's Safari, as
// it says it's a Mac; anyone can still say they're something else.
//
// It also answers OpenRouter's sign-in callback (`/auth/openrouter`) for Trek on iPhone and iPad:
// OpenRouter sends the user back to this https address with a one-time code, and the worker
// passes it on to the app's sign-in sheet (`trek-openrouter://callback`). The code is useless
// without the secret the app kept (PKCE), so nothing here stores or logs it.
//
// One file, importing nothing: Pages takes it as it is. Tested by script/site/test/iphone.test.mjs,
// and `script/site/serve.mjs` runs it as Pages does.

/** The iPhone page, served at the remote's address. */
const IPHONE_PAGE = '/remote/iphone/';

/**
 * What `_headers` gives `/remote/*`. Pages doesn't add `_headers` to what a worker answers, so
 * they're set here (the test checks they're the same).
 */
const REMOTE_HEADERS = {
  'Strict-Transport-Security': 'max-age=31536000; includeSubDomains',
  'X-Content-Type-Options': 'nosniff',
  'X-Frame-Options': 'DENY',
  'Referrer-Policy': 'strict-origin-when-cross-origin',
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Content-Security-Policy':
    "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self'; connect-src 'self' https:; worker-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  'Permissions-Policy': 'accelerometer=(), camera=(self), geolocation=(), gyroscope=(), magnetometer=(), microphone=(self), payment=(), usb=()',
  'Cache-Control': 'no-cache',
  'X-Robots-Tag': 'noindex',
};

/** An iPhone, iPad or iPod by its User-Agent (`appleMobile` in platform.js, without the touch screen). */
function appleMobile(userAgent) {
  const ua = String(userAgent || '');
  return !/Android/.test(ua) && /\b(iPhone|iPad|iPod)\b/.test(ua);
}

/** Where OpenRouter's sign-in comes back to, and where the app's sign-in sheet listens. */
const OPENROUTER_CALLBACK = '/auth/openrouter';
const OPENROUTER_APP = 'trek-openrouter://callback';

/**
 * OpenRouter's callback, passed to the app: only `code` and `state`, and only when they're plain
 * (letters, digits, `-`, `_`, `.`, `~`), so nothing else rides along to the app.
 */
function openrouterRedirect(url) {
  const out = new URLSearchParams();
  for (const name of ['code', 'state']) {
    const value = url.searchParams.get(name);
    if (value && /^[A-Za-z0-9._~-]{1,512}$/.test(value)) out.set(name, value);
  }
  const query = out.toString();
  return new Response(null, {
    status: 302,
    headers: {
      Location: OPENROUTER_APP + (query ? `?${query}` : ''),
      'Cache-Control': 'no-store',
      'Referrer-Policy': 'no-referrer',
      'X-Robots-Tag': 'noindex',
      'Strict-Transport-Security': 'max-age=31536000; includeSubDomains',
    },
  });
}

function remotePage(path) {
  return path === '/remote/' || path === '/remote/index.html';
}

export { openrouterRedirect, OPENROUTER_APP, OPENROUTER_CALLBACK };

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if ((url.pathname === OPENROUTER_CALLBACK || url.pathname === OPENROUTER_CALLBACK + '/') && ['GET', 'HEAD'].includes(request.method)) {
      return openrouterRedirect(url);
    }
    if (!remotePage(url.pathname) || !['GET', 'HEAD'].includes(request.method)) return env.ASSETS.fetch(request);
    const iphone = appleMobile(request.headers.get('User-Agent'));
    // The iPhone page asked for afresh, without the remote's validators: a 304 would keep the remote.
    const got = iphone ? await env.ASSETS.fetch(new Request(new URL(IPHONE_PAGE, url), { method: request.method })) : await env.ASSETS.fetch(request);
    // A redirect (`/remote/index.html` to `/remote/`) goes as it is.
    if (got.status >= 300 && got.status < 400 && got.status !== 304) return got;
    const headers = new Headers(got.headers);
    for (const [name, value] of Object.entries(REMOTE_HEADERS)) headers.set(name, value);
    // The same address answers two ways: a cache must keep them apart.
    headers.set('Vary', 'User-Agent');
    return new Response(got.body, { status: got.status, statusText: got.statusText, headers });
  },
};
