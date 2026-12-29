// Run before any script of a real page's: whoever asks whether less motion is wanted hears yes. The
// question itself is still the engine's, so what comes back is as real as ever.
(() => {
  const own = window.matchMedia;
  window.matchMedia = function matchMedia(asked) {
    return own.call(window, String(asked)
      .replace(/\(\s*prefers-reduced-motion\s*:\s*no-preference\s*\)/gi, '(max-width: 0px)')
      .replace(/\(\s*prefers-reduced-motion\s*(:\s*reduce\s*)?\)/gi, '(min-width: 0px)'));
  };
})();
