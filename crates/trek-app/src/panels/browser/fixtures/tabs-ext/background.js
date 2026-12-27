importScripts('logins.js');
let heard = [];
chrome.tabs.onUpdated.addListener((id, change, tab) => heard.push({ event: 'updated', id, change: change.url || '', status: change.status || '', url: tab.url || '', login: loginFor(tab) }));
chrome.tabs.onCreated.addListener((tab) => heard.push({ event: 'created', id: tab.id, url: tab.url || '' }));
chrome.webNavigation.onHistoryStateUpdated.addListener((d) => heard.push({ event: 'history', id: d.tabId, url: d.url }));
chrome.runtime.onMessage.addListener((message, sender, answer) => {
  if (message === 'page') heard.push({ event: 'page', id: sender.tab.id, url: sender.tab.url || '', login: loginFor(sender.tab) });
  if (message === 'heard') answer(heard);
  if (message === 'forget') { heard = []; answer(true); }
});
