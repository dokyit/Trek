// Which phones the web remote is for. For now that's Android phones (and a computer's browser);
// an iPhone or iPad is sent to Trek for iPhone on the App Store (`/remote/iphone/`). The site's
// worker (`site/_worker.js`) does the same from the User-Agent before the page is sent; this
// also catches what it can't see: an iPad's Safari, which says it's a Mac, and a copy the
// service worker kept from before. A nudge, not a lock: a browser may say what it likes.

/** Trek for iPhone (and iPad) on the App Store. */
export const APP_STORE = 'https://apps.apple.com/app/trek-coding-agent-inbox/id6844135022';

/** Where an iPhone or iPad is sent instead of the remote. */
export const IPHONE_PAGE = '/remote/iphone/';

/**
 * An iPhone, iPad or iPod, from what the browser says. Every browser there names the device,
 * except an iPad's when it asks for desktop sites (Safari's default): it says it's a Mac, and only
 * its touch screen gives it away, as no Mac has one. Android's Firefox asking for desktop sites
 * says it's a Mac too, with a touch screen, so a Gecko browser (`Firefox/`) isn't taken for one.
 */
export function appleMobile(userAgent = '', maxTouchPoints = 0) {
  const ua = String(userAgent);
  if (/Android/.test(ua)) return false;
  if (/\b(iPhone|iPad|iPod)\b/.test(ua)) return true;
  return /\bMacintosh\b/.test(ua) && !/Firefox\//.test(ua) && Number(maxTouchPoints) > 1;
}

/** This browser, as `appleMobile` reads it. */
export function isAppleMobile(nav = globalThis.navigator) {
  return !!nav && appleMobile(nav.userAgent, nav.maxTouchPoints);
}
