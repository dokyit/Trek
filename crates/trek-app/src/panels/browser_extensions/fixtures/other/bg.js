// The other fixture's background: each command does one thing to a tab, and answers what came of
// it (`{ok}` or `{error}`).
const commands = {
  tabs: async () => (await chrome.tabs.query({})).map((t) => [t.id, t.url]),
  create: async (url) => { const tab = await chrome.tabs.create({ url }); return tab ? tab.url || tab.pendingUrl || 'a tab' : null; },
  script: async ({ id, all }) => (await chrome.scripting.executeScript({
    target: { tabId: id, allFrames: all }, world: 'MAIN', func: () => location.href,
  })).map((r) => r.result),
  style: async ({ id }) => {
    await chrome.scripting.insertCSS({ target: { tabId: id, allFrames: true }, css: 'html { outline: 3px dashed red; }' });
    return 'styled';
  },
  register: async (site) => {
    await chrome.scripting.registerContentScripts([{ id: 'other', matches: [site], js: ['content.js'], allFrames: true }]);
    const held = await chrome.scripting.getRegisteredContentScripts();
    await chrome.scripting.unregisterContentScripts({ ids: ['other'] });
    return held.map((script) => script.matches);
  },
  update: async ({ id, url }) => { await chrome.tabs.update(id, { url }); return 'sent'; },
};
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (!message || !commands[message.command]) return false;
  commands[message.command](message.arg)
    .then((value) => reply({ ok: value }), (e) => reply({ error: String(e && e.message || e) }));
  return true;
});
