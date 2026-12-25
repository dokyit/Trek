// Interactive illustrations only. These examples never send a prompt or connect to a computer.
(() => {
  const cat = document.querySelector(".mascot");
  const result = document.querySelector(".pick-result");
  cat.disabled = false;
  cat.addEventListener("click", () => {
    const show = cat.getAttribute("aria-pressed") !== "true";
    cat.setAttribute("aria-pressed", String(show));
    result.textContent = show ? "Updated mascot.svg. Tap to undo." : "Select mascot.svg";
  });

  const motion = matchMedia("(prefers-reduced-motion: no-preference)");

  // Each illustration owns one pending step. Scrolling past it or switching
  // tabs stops the clock. Re-entering gives the current step its full time.
  function autoplay(stage, controls, reset) {
    let visible = false, timer, step, delay, pointing = false, held = false;
    function play() {
      clearTimeout(timer);
      const active = visible && !held && !document.hidden && motion.matches;
      stage.classList.toggle("playing", active);
      if (!active || !step || pointing || controls.querySelector(":is(button, input, a, strong):focus-visible")) return;
      timer = setTimeout(step, delay);
    }
    controls.addEventListener("pointermove", event => {
      if (event.pointerType === "touch") return;
      const over = !!event.target.closest("button, label");
      if (pointing !== over) {
        pointing = over;
        play();
      }
    });
    controls.addEventListener("pointerleave", () => { pointing = false; play(); });
    // A control that left the page with the click is no longer under the pointer.
    controls.addEventListener("click", event => { pointing &&= !!event.target.offsetParent; play(); });
    controls.addEventListener("focusin", play);
    controls.addEventListener("focusout", () => queueMicrotask(play));
    document.addEventListener("visibilitychange", play);
    motion.addEventListener("change", () => {
      if (!motion.matches && step && !controls.matches(":focus-within")) reset();
      play();
    });
    new IntersectionObserver(entries => {
      visible = entries.at(-1).intersectionRatio >= .35;
      if (!visible) pointing = held = false;
      play();
    }, { threshold: .35 }).observe(stage);
    // A picture without buttons plays on under a resting pointer. A click or tap on it pauses it
    // and another plays it. Selecting its text is neither.
    if (!stage.querySelector("button")) stage.addEventListener("click", () => {
      if (getSelection().isCollapsed) held = !held;
      play();
    });
    return (next, ms) => {
      step = next;
      delay = ms;
      play();
    };
  }

  // Claude Code asks, Codex finds a problem, Claude Code fixes it. Without motion all three
  // steps stay in view, as they are in the page's own HTML.
  const relay = document.querySelector(".relay");
  const scheduleRelay = autoplay(relay, relay.parentElement, resetRelay);
  function resetRelay() {
    if (motion.matches) showStep(1);
    else {
      delete relay.dataset.step;
      scheduleRelay(resetRelay, 0);
    }
  }
  function showStep(number) {
    relay.querySelector(".sending")?.classList.remove("sending");
    relay.dataset.step = number;
    if (number === relay.children.length) return scheduleRelay(resetRelay, 2400);
    scheduleRelay(() => {
      relay.children[number - 1].classList.add("sending");
      scheduleRelay(() => showStep(number + 1), 500);
    }, 900);
  }
  resetRelay();

  // The laptop sends its tests to the paired computer and the result comes back. Without motion
  // the result is already in, as it is in the page's own HTML.
  const bench = document.querySelector(".bench");
  const scheduleTest = autoplay(bench, bench.parentElement, resetTest);
  function resetTest() {
    bench.classList.remove("running");
    bench.classList.toggle("complete", !motion.matches);
    scheduleTest(startTest, 1400);
  }
  function startTest() {
    scheduleTest(null);
    bench.classList.remove("complete");
    bench.classList.add("running");
  }
  function finish() {
    if (!bench.classList.contains("running")) return;
    bench.classList.replace("running", "complete");
    scheduleTest(resetTest, 3200);
  }
  const packet = bench.querySelector(".cable i");
  packet.addEventListener("animationend", finish);
  packet.addEventListener("animationcancel", finish);
  resetTest();

  const inbox = document.querySelector("#inbox");
  const slips = inbox.querySelector(".slips");
  const count = inbox.querySelector(".waiting");
  const clear = inbox.querySelector(".all-clear");
  const notice = inbox.querySelector("[role=status]");
  const scheduleInbox = autoplay(inbox.querySelector(".dispatch"), inbox, resetInbox);
  const requests = [...slips.querySelectorAll("button")].map(button => {
    const thread = document.getElementById(button.getAttribute("aria-controls"));
    const state = document.getElementById(thread.id.replace("-thread", "-state"));
    return { button, thread, state, initial: state.textContent };
  });

  function resetInbox() {
    for (const { button, thread, state, initial } of requests) {
      thread.reset();
      thread.hidden = true;
      thread.classList.remove("preview");
      button.hidden = false;
      state.textContent = initial;
      state.classList.remove("resolved");
    }
    clear.hidden = true;
    slips.hidden = false;
    count.textContent = requests.length;
    notice.textContent = "";
    scheduleInbox(demonstrate, 3200);
  }

  // Illustrate the choice without submitting a form, moving focus or
  // announcing simulated decisions to someone reading the page.
  function demonstrate() {
    const request = requests.find(item => !item.button.hidden);
    const { thread } = request;
    slips.hidden = true;
    thread.hidden = false;
    scheduleInbox(() => {
      thread.classList.add("preview");
      const choice = thread.querySelector("input") || thread.querySelector("[value=Allowed]");
      scheduleInbox(() => resolve(request, choice.value, false), 1300);
    }, 1700);
  }

  function resolve(request, decision, interactive) {
    const { button, thread, state } = request;
    state.textContent = decision;
    state.classList.add("resolved");
    button.hidden = true;
    thread.hidden = true;
    const next = slips.querySelector("button:not([hidden])");
    count.textContent = next ? "1" : "0";
    slips.hidden = !next;
    clear.hidden = !!next;
    if (interactive) {
      const project = state.parentElement.querySelector("strong").textContent;
      notice.textContent = project + ". " + decision + (next ? ". One request left." : ". No requests left.");
      (next || clear.querySelector("strong")).focus();
    }
    if (next) scheduleInbox(demonstrate, interactive ? 6000 : 2200);
    else scheduleInbox(resetInbox, 4200);
  }

  for (const request of requests) {
    const { button, thread } = request;
    button.disabled = false;
    button.addEventListener("click", () => {
      scheduleInbox(null);
      slips.hidden = true;
      thread.hidden = false;
      const target = thread.querySelector(":checked") || thread.querySelector("input, button[type=submit]");
      target.focus();
    });
    function takeOver() {
      scheduleInbox(null);
      thread.classList.remove("preview");
    }
    thread.addEventListener("pointerdown", takeOver);
    thread.addEventListener("focusin", takeOver);
    thread.addEventListener("change", takeOver);
    thread.querySelector("button[type=button]").addEventListener("click", () => {
      thread.hidden = true;
      slips.hidden = false;
      button.focus();
      scheduleInbox(demonstrate, 6000);
    });
    thread.addEventListener("submit", event => {
      event.preventDefault();
      resolve(request, thread.querySelector(":checked")?.value || event.submitter.value, true);
    });
  }
  resetInbox();
  inbox.classList.add("ready");
})();
