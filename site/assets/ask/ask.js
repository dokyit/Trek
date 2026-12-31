/* trekdesktop.com, every page but the home page. All of it is extra: without this file each page reads
   the same. site.js has the downloads. This file has:

   1. the captures that can be explored (a feature page’s stage);
   2. the page: the list of its sections, the docs search, copy buttons on code, and tables and
      code that scroll sideways from the keyboard.
   Optional transitions respect reduced motion. */
(() => {
  "use strict";
  const root = document.documentElement;
  const all = (s, el = document) => Array.from(el.querySelectorAll(s));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const dark = matchMedia("(prefers-color-scheme: dark)");

  // Call attention to the control once, as it becomes visible. Never
  // replace keyboard focus or leave a highlight on a selected thread.
  const invited = new WeakSet();
  const hints = !calm && "IntersectionObserver" in window && new IntersectionObserver(entries => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      const button = e.target;
      hints.unobserve(button);
      const panel = button.closest(".stage");
      if (invited.has(panel)) continue;
      invited.add(panel);
      button.classList.add("invite");
      button.onanimationend = () => button.classList.remove("invite");
    }
  }, {threshold: 0.6});
  function invite(button) {
    if (hints) hints.observe(button);
  }
  for (const button of all(".stage .detail:first-of-type button:first-of-type")) invite(button);

  for (const stage of all(".stage")) {
    const states = all(".detail", stage);
    states.forEach((state, i) => {
      for (const button of all("button", state)) {
        if (button.dataset.rect) {
          const [x, y, w, h] = button.dataset.rect.split(",").map(Number);
          const image = state.querySelector("img");
          const horizontal = n => `calc(var(--full-w, 100%) * ${n / Number(image.getAttribute("width"))})`;
          const vertical = n => `calc(var(--full-h, 100%) * ${n / Number(image.getAttribute("height"))})`;
          Object.assign(button.style, {left:horizontal(x), top:vertical(y), width:horizontal(w), height:vertical(h)});
        }
        button.onclick = () => {
          const keyboard = button.matches(":focus-visible");
          const index = Number(button.dataset.next ?? (i === 0 ? 1 : 0));
          const next = states[index];
          state.hidden = true;
          next.hidden = false;
          stage.dataset.state = index;
          stage.querySelector("[role=status]").textContent = next.querySelector("img").alt;
          if (keyboard) next.querySelector(i === 2 ? ".send-request" : "button").focus({preventScroll:true});
        };
      }
    });
  }

  // The pictures a press brings wait until they are wanted, so they can't keep a page loading and no
  // request is made for a picture nobody asked for. A pointer, a finger or the keyboard arriving at a
  // stage or a window is the sign: its other pictures are asked for then, so the press finds them there.
  for (const panel of all(".stage")) {
    const want = () => {
      for (const type of ["pointerenter", "touchstart", "focusin"]) panel.removeEventListener(type, want);
      for (const img of all('img[loading="lazy"]', panel)) img.loading = "eager";
    };
    for (const type of ["pointerenter", "touchstart", "focusin"]) panel.addEventListener(type, want, {passive: true});
  }

  /* ---- 2. the page ---- */
  // Native fragment links own history, focus and scrolling, including with script off.
  for (const nav of all('nav[aria-label="On this page"]')) {
    const button = nav.querySelector("button");
    const list = nav.querySelector("div");
    const sections = all('a[href^="#"]', nav).map(link => ({
      link, target: document.getElementById(decodeURIComponent(link.hash.slice(1)))
    })).filter(s => s.target);
    if (!sections.length) continue;

    let active, frame, atEnd = false, chosen = location.hash;
    function update() {
      frame = null;
      const offset = parseFloat(getComputedStyle(root).scrollPaddingTop) || 0;
      const line = offset + Math.min(96, innerHeight * 0.12);
      let current = sections[0], top = -Infinity;
      for (const section of sections) {
        const y = section.target.getBoundingClientRect().top;
        // Comparison cards can start on the same row. Prefer the one explicitly linked.
        if (y <= line && (y > top || (y === top && section.link.hash === location.hash))) {
          current = section;
          top = y;
        }
      }
      // Several headings can share the last scroll position. Honour a direct
      // link there, then forget it once the reader scrolls back up.
      const end = scrollY + innerHeight >= root.scrollHeight - 2;
      if (end) {
        const linked = sections.find(s => s.link.hash === chosen);
        if (linked && linked.target.getBoundingClientRect().top >= offset - 2) current = linked;
        else if (scrollY > 0) current = sections.at(-1);
      } else if (atEnd) {
        chosen = "";
      }
      atEnd = end;
      if (current !== active) {
        active?.link.removeAttribute("aria-current");
        active = current;
        active.link.setAttribute("aria-current", "location");
        button.textContent = active.link.textContent;
      }
      // Only move the list. scrollIntoView here would move the article as well.
      const box = active.link.getBoundingClientRect(), bounds = list.getBoundingClientRect();
      if (box.top < bounds.top) list.scrollTop += box.top - bounds.top;
      if (box.bottom > bounds.bottom) list.scrollTop += box.bottom - bounds.bottom;
      if (box.left < bounds.left) list.scrollLeft += box.left - bounds.left;
      if (box.right > bounds.right) list.scrollLeft += box.right - bounds.right;
    }
    function schedule() {
      if (!frame) frame = requestAnimationFrame(update);
    }
    function expand(open) {
      button.setAttribute("aria-expanded", String(open));
      schedule();
    }
    button.addEventListener("click", () => expand(button.getAttribute("aria-expanded") !== "true"));
    list.addEventListener("click", e => {
      const link = e.target.closest("a");
      if (!link) return;
      chosen = link.hash;
      expand(false);
    });
    addEventListener("hashchange", () => { chosen = location.hash; schedule(); });
    nav.addEventListener("keydown", e => {
      if (e.key === "Escape") { expand(false); button.focus(); }
    });
    document.addEventListener("pointerdown", e => { if (!nav.contains(e.target)) expand(false); });
    for (const event of ["scroll", "resize", "pageshow"]) addEventListener(event, schedule);
    new ResizeObserver(schedule).observe(document.body);
    update();
  }

  const search = document.querySelector(".search");
  if (search) {
    const trigger = document.querySelector(".find");
    const input = search.querySelector("input");
    const items = all("a", search);
    const results = () => items.filter(a => !a.hidden);
    // The words of every section (docs-search.js) are asked for when the search is first opened, not
    // with the page: until they arrive the search finds titles, and then it filters again.
    let asked = false;
    const words = () => (typeof trekDocsIndex === "undefined" ? {} : trekDocsIndex);
    function index() {
      if (asked) return;
      asked = true;
      const script = document.createElement("script");
      script.src = search.dataset.index;
      script.onload = filter;
      script.onerror = () => { asked = false; script.remove(); };
      document.head.append(script);
    }
    function filter() {
      const terms = input.value.toLowerCase().trim().split(/\s+/);
      const more = words();
      for (const a of items) {
        const text = a.textContent.toLowerCase() + " " + (more[a.getAttribute("href")] || "");
        a.hidden = !terms.every(term => text.includes(term));
      }
      search.querySelector("p").hidden = !!results().length;
      search.querySelector("nav").scrollTop = 0;
    }
    function open() {
      index();
      search.showModal();
      input.select();
    }
    trigger.hidden = false;
    trigger.addEventListener("click", open);
    input.addEventListener("input", filter);
    search.addEventListener("click", e => {
      if (e.target.closest("button, a") || e.target === search) search.close();
    });
    document.addEventListener("keydown", e => {
      if (!search.open) {
        if (e.key === "/" || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k")) {
          e.preventDefault();
          open();
        }
      } else if (e.key === "Enter" && e.target === input) {
        results()[0]?.click();
      } else if (["ArrowUp", "ArrowDown"].includes(e.key)) {
        e.preventDefault();
        const links = results();
        const i = links.indexOf(document.activeElement);
        (links[i + (e.key === "ArrowDown" ? 1 : -1)] || input).focus();
      }
    });
    for (const pre of all(".prose pre")) {
      const bar = document.createElement("div");
      bar.className = "command";
      const button = document.createElement("button");
      button.textContent = "Copy";
      button.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(pre.textContent);
          button.textContent = "Copied";
        } catch {
          getSelection().selectAllChildren(pre);
          button.textContent = "Selected";
        }
        setTimeout(() => button.textContent = "Copy", 2000);
      });
      pre.before(bar);
      bar.append(pre, button);
    }
  }

  // Code or a table that scrolls sideways can be reached and scrolled from the keyboard, for as
  // long as there is something to scroll.
  if ("ResizeObserver" in window) {
    const sizes = new ResizeObserver((entries) => {
      for (const { target: el } of entries) {
        const scrolls = el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== "visible";
        if (scrolls === el.hasAttribute("tabindex")) continue;
        if (scrolls) {
          el.tabIndex = 0;
          el.setAttribute("role", "group");
          el.setAttribute("aria-label", el.matches("pre") ? "Code, scrolls sideways" : "Table, scrolls sideways");
        } else for (const name of ["tabindex", "role", "aria-label"]) el.removeAttribute(name);
      }
    });
    for (const el of all(".prose pre, .table, .table-scroll, .mx-hub")) sizes.observe(el);
  }
  // A change of system theme repaints at once: nothing fades through a mix of both. Turning
  // transitions off also cuts short any that the change has already started.
  let retheme = 0;
  dark.addEventListener("change", () => {
    root.classList.add("is-retheme");
    clearTimeout(retheme);
    retheme = setTimeout(() => root.classList.remove("is-retheme"), 200);
  });
})();
