/* Runs before the page is drawn: tells the styles that script is on, so a first screen that script
   stages can wait for it (and shows anyway if it never arrives), whether the opening plays, and which system the visitor is
   on, so the download never shows another system's button first. */
(() => {
  const root = document.documentElement;
  root.classList.add("js");
  const asked = (new URLSearchParams(location.search).get("os") || "").toLowerCase();
  const plat = `${(navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || ""} ${navigator.userAgent || ""}`;
  root.dataset.os0 = asked.startsWith("win") ? "win" : asked === "linux" ? "linux" : asked.startsWith("mac") ? "mac"
    : /iPhone|iPad|iPod|Android/i.test(plat) ? "mac" : /Win/i.test(plat) ? "win" : /Mac/i.test(plat) ? "mac" : /Linux|X11|CrOS/i.test(plat) ? "linux" : "mac";
  // A phone, where nothing can be installed: the card offers to send the page to a computer.
  // Known here so the card is laid out that way from the first paint (ask.js wires the button).
  const ua = navigator.userAgent || "";
  if (!asked && ((navigator.userAgentData && navigator.userAgentData.mobile) || /iPhone|iPad|iPod|Android/i.test(ua)
    || (/Mac/i.test(plat) && navigator.maxTouchPoints > 1))) root.dataset.phone = "";
})();
