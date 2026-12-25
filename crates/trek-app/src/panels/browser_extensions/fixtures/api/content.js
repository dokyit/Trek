// In the check's pages: a frame of the extension's own, which keeps its web process going, and
// word of where it runs (its address, as WebKit tells the page).
addEventListener('message', event => {
  if (event.data === 'fixture frame') document.documentElement.dataset.frame = event.origin;
});
const frame = document.createElement('iframe');
frame.src = chrome.runtime.getURL('frame.html');
document.body.append(frame);
