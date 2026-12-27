// In the extension's frame in a page: word to the page that it runs, and from where.
if (parent !== window) parent.postMessage('fixture frame', '*');
// What another extension left on this document, for the page to tell the check.
addEventListener('message', (e) => {
  if (e.data !== 'fixture look') return;
  const { dataset } = document.documentElement;
  const seen = [dataset.other || 'nothing', getComputedStyle(document.documentElement).outlineStyle];
  parent.postMessage(`fixture seen ${seen.join(' ')}`, '*');
});
