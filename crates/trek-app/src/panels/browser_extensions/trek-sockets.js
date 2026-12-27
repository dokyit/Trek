// Added by Trek: holds the WebSockets of an extension's background (trek-shim.js says why), in a
// hidden page of the extension's own. The two talk over a BroadcastChannel, which only the
// extension's own pages and background hear.
(() => {
  const channel = new BroadcastChannel('trek-sockets');
  const tell = (method) => {
    try {
      Promise.resolve(chrome.runtime.sendNativeMessage('dev.trek.browser', { method, args: null })).catch(() => {});
    } catch {}
  };
  // The background's run these belong to: a new run (it slept, or started again) starts with none.
  let run = null;
  const open = new Map();
  const say = (id, event, more) => channel.postMessage({ to: 'background', run, id, event, ...more });
  const drop = () => {
    for (const socket of open.values()) {
      socket.onopen = socket.onmessage = socket.onerror = socket.onclose = null;
      try { socket.close(); } catch {}
    }
    open.clear();
  };
  // What a socket sends or gets keeps the background awake, as in Chrome.
  let told = 0;
  const active = () => {
    if (Date.now() - told < 10000) return;
    told = Date.now();
    tell('sockets.active');
  };
  const start = (id, { url, protocols }) => {
    let socket;
    try {
      socket = new WebSocket(url, protocols);
    } catch {
      say(id, 'error');
      say(id, 'close', { code: 1006, reason: '', wasClean: false });
      return;
    }
    socket.binaryType = 'arraybuffer';
    open.set(id, socket);
    socket.onopen = () => { active(); say(id, 'open', { protocol: socket.protocol, extensions: socket.extensions }); };
    socket.onmessage = (e) => { active(); say(id, 'message', { data: e.data, origin: e.origin }); };
    socket.onerror = () => say(id, 'error');
    socket.onclose = (e) => {
      open.delete(id);
      say(id, 'close', { code: e.code, reason: e.reason, wasClean: e.wasClean });
    };
  };
  let unanswered = 0;
  channel.onmessage = ({ data: m }) => {
    if (!m || m.to !== 'page') return;
    unanswered = 0;
    if (m.run !== run) { drop(); run = m.run; }
    if (m.do === 'hello') { channel.postMessage({ to: 'background', run, event: 'ready' }); return; }
    if (m.do === 'open') { start(m.id, m); return; }
    const socket = open.get(m.id);
    if (!socket) return;
    if (m.do === 'send') { active(); socket.send(m.data); }
    if (m.do === 'close') { if (m.code === undefined) socket.close(); else socket.close(m.code, m.reason); }
  };
  // A background that stopped can't say so: when it no longer answers, its sockets close.
  setInterval(() => {
    if (!open.size) { unanswered = 0; return; }
    if (unanswered >= 2) {
      for (const id of open.keys()) say(id, 'close', { code: 1006, reason: '', wasClean: false });
      drop();
      return;
    }
    unanswered += 1;
    channel.postMessage({ to: 'background', run, event: 'there?' });
  }, 15000);
  channel.postMessage({ to: 'background', event: 'ready' });
})();
