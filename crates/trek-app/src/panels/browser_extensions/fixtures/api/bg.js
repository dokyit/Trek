// The fixture's background: each command from its page (options.js) calls one API and answers
// what came of it; events the APIs send are kept in storage.local's `events`.
const record = async (entry) => {
  const { events = [] } = await chrome.storage.local.get('events');
  events.push(entry);
  await chrome.storage.local.set({ events });
};
chrome.notifications.onClicked.addListener((id) => record({ event: 'clicked', id }));
chrome.notifications.onButtonClicked.addListener((id, button) => record({ event: 'button', id, button }));
chrome.notifications.onClosed.addListener((id, byUser) => record({ event: 'closed', id, byUser }));

// This run of the background, told apart from another (`run`): a new one starts at 1 again.
let asked = 0;

// The first new value a cookie called `fixture` got (`cookie`).
let cookieChanged;
const cookieHeard = new Promise((r) => { cookieChanged = r; });
chrome.cookies.onChanged.addListener(({ cookie, removed, cause }) => {
  if (cookie.name === 'fixture' && !removed) cookieChanged([cookie.value, cookie.domain, removed, cause]);
});

const commands = {
  run: () => ++asked,
  cookie: () => cookieHeard,
  permissions: async () => ({
    optional: await chrome.permissions.contains({ permissions: ['privacy'] }),
    called: await new Promise((r) => chrome.permissions.contains({ permissions: ['privacy'] }, r)),
    held: await chrome.permissions.contains({ permissions: ['idle', 'tabs'] }),
    asked: await chrome.permissions.request({ permissions: ['privacy'] }),
    all: (await chrome.permissions.getAll()).permissions.includes('idle'),
  }),
  shim: () => ({
    notifications: typeof chrome.notifications, offscreen: typeof chrome.offscreen,
    identity: typeof chrome.identity, idle: typeof chrome.idle, downloads: typeof chrome.downloads,
    managed: typeof chrome.storage.managed, world: chrome.scripting.ExecutionWorld && chrome.scripting.ExecutionWorld.MAIN,
    history: typeof chrome.webNavigation.onHistoryStateUpdated,
  }),
  notify: () => chrome.notifications.create('n1', {
    type: 'basic', iconUrl: 'icon.png', title: 'Fixture says hi', message: 'From the background',
    buttons: [{ title: 'Yes' }, { title: 'No' }],
  }),
  all: () => chrome.notifications.getAll(),
  clear: () => chrome.notifications.clear('n1'),
  events: async () => (await chrome.storage.local.get('events')).events || [],
  offscreen: async () => {
    if (!(await chrome.offscreen.hasDocument())) {
      await chrome.offscreen.createDocument({ url: 'offscreen.html', reasons: ['DOM_PARSER'], justification: 'parse' });
    }
    // The offscreen page parses HTML (a DOMParser, which a worker hasn't) and answers.
    for (let i = 0; i < 50; i++) {
      try {
        const answer = await chrome.runtime.sendMessage({ to: 'offscreen', html: '<p id=x>parsed</p>' });
        if (answer) return answer;
      } catch {}
      await new Promise((r) => setTimeout(r, 100));
    }
    return 'no answer';
  },
  // One socket's whole life, to a server that sends back what it gets.
  socket: (arg) => new Promise((resolve) => {
    const socket = new WebSocket(arg, 'echo');
    const seen = [];
    socket.binaryType = 'arraybuffer';
    socket.onopen = () => { seen.push(`open ${socket.protocol}`); socket.send('hello'); };
    socket.onmessage = ({ data }) => {
      if (typeof data === 'string') { seen.push(data); socket.send(new Uint8Array([1, 2, 255])); return; }
      seen.push([...new Uint8Array(data)]);
      socket.close(3001, 'done');
    };
    socket.onclose = ({ code, reason }) => { seen.push(`closed ${code} ${reason}`); resolve(seen); };
  }),
  idle: () => chrome.idle.queryState(60),
  native: () => chrome.runtime.sendNativeMessage('com.trek.fixture_echo', { ping: 1 }),
  port: () => new Promise((resolve) => {
    const port = chrome.runtime.connectNative('com.trek.fixture_echo');
    port.onMessage.addListener((m) => { resolve(m); port.disconnect(); });
    port.onDisconnect.addListener(() => resolve({ disconnected: chrome.runtime.lastError ? chrome.runtime.lastError.message : true }));
    port.postMessage({ port: 2 });
  }),
  auth: (arg) => chrome.identity.launchWebAuthFlow({ url: arg, interactive: true }),
  redirect: () => chrome.identity.getRedirectURL('cb'),
  download: () => chrome.downloads.download({ url: 'data:text/plain,hello%20from%20the%20fixture', filename: 'trek-fixture.txt' }),
  // A page of its own, opened as a tab: answered, found again, and closed.
  page: async () => {
    const url = chrome.runtime.getURL('offscreen.html?page');
    const there = async () => (await chrome.tabs.query({})).filter((t) => t.url === url).map((t) => t.id);
    const tab = await chrome.tabs.create({ url });
    let found = [];
    for (let i = 0; i < 50 && !found.length; i++) { found = await there(); await new Promise((r) => setTimeout(r, 100)); }
    await chrome.tabs.update(tab.id, { active: true });
    await chrome.tabs.remove(tab.id);
    return { found: found.length === 1 && found[0] === tab.id, left: (await there()).length };
  },
  tab: (arg) => chrome.tabs.create({ url: arg }).then((tab) => ({ id: tab && tab.id, url: tab && (tab.pendingUrl || tab.url) })),
};
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (!message || !message.command || !commands[message.command]) return false;
  Promise.resolve()
    .then(() => commands[message.command](message.arg))
    .then((value) => reply({ ok: value === undefined ? null : value, origin: sender.origin }), (e) => reply({ error: String(e && e.message || e) }));
  return true;
});
