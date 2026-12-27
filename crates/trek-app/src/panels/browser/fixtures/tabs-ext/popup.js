chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => {
  window.said = { url: tab?.url || '', login: tab ? loginFor(tab) : '' };
  document.getElementById('login').textContent = window.said.login || 'No login for this page';
});
