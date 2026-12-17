// Pictures too tall to be read whole at the height an answer or a note shows one: a page's
// full-length screenshot, not a phone's screen. What shows of it is its top, as wide as it may be,
// fading out where it's cut under "See all"; opened, it's as wide as the screen and scrolls. The
// Mac and the iPhone have the same rule (`long_picture.rs`, `LongPicture.swift`).
//
// Only from a computer that sends the part asked for (`long_pictures`, Trek 0.4.82): an older one
// is asked as before, and what it sends is drawn as before.

import { useLayoutEffect, useRef } from '../vendor/hooks.mjs';
import { html, Icon, addIcons } from './ui.js';
import * as app from './model.js';

addIcons({ 'arrow-down': '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>' });

/** This many times as tall as it's wide: more than any phone's screen (a folded one's is 2.57). */
export const RATIO = 2.6;
/** One with fewer pixels across isn't blown up to the column's width: a ruler, a rule. */
export const NARROWEST = 240;

export function isLong(width, height) {
  return width >= NARROWEST && height > width * RATIO;
}

/** Whether the computer sends the part of a long picture it's asked for. */
export const served = () => app.has('long_pictures');

/** `msg` asking for a picture `px` at most, and of a long one its `part`: `top` or `whole`. */
export function asking(msg, px, part) {
  return { ...msg, max_px: px, ...(served() ? { long: part } : {}) };
}

/** Whether `got` (a reply's `width`, `height`, `cut`) is a long picture, or the top of one. */
export function longOne(got) {
  return served() && (!!got.cut || isLong(got.width, got.height));
}

/** What a screen reader hears of a long picture whose top shows. */
export function longLabel(label) {
  return `${label}, long picture. Only its top shows here. Opens all of it full screen`;
}

/** There's more than shows. The picture's own label says it to a screen reader. */
export function SeeAll() {
  return html`<span class="see-all" aria-hidden="true"><${Icon} name="arrow-down" size="s" />See all</span>`;
}

/** The same, for a picture in an answer's markdown, which lives in its own DOM. */
export function seeAllNode() {
  const pill = document.createElement('span');
  pill.className = 'see-all';
  pill.setAttribute('aria-hidden', 'true');
  pill.innerHTML = '<svg class="icon s" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14"/><path d="m19 12-7 7-7-7"/></svg>';
  pill.append('See all');
  return pill;
}

/**
 * A long picture opened: as wide as the screen (a point a pixel at most), from its top, scrolled
 * by a finger, the wheel or the keys. `zoom` draws it that many times as wide; `box` is the
 * element that scrolls. It has the keyboard while it's open, and gives it back.
 */
export function LongPage({ url, label, width, zoom = 1, box, style }) {
  const mine = useRef(null);
  const scroller = box || mine;
  // Before it's painted: a key pressed as soon as the picture shows is the picture's, not the page's
  // behind it.
  useLayoutEffect(() => {
    const before = document.activeElement;
    scroller.current?.focus({ preventScroll: true });
    return () => before?.isConnected && before.focus?.({ preventScroll: true });
  }, []);
  return html`<div class=${`long-page ${zoom > 1 ? 'zoomed' : ''}`} ref=${scroller} tabindex="0" role="group" aria-label=${`${label}, long picture`} style=${style}>
    <img src=${url} alt=${label} draggable="false" style=${{ width: `calc(min(100%, ${Math.max(width || 0, NARROWEST)}px) * ${zoom})` }} />
  </div>`;
}
