// What `network.onNavigated` said, left on the panels' window for the check.
const went = [];
chrome.devtools.panels.create('Tabs check', '', 'popup.html');
chrome.devtools.network.onNavigated.addListener((url) => { went.push(url); parent.document.body.dataset.went = JSON.stringify(went); });
