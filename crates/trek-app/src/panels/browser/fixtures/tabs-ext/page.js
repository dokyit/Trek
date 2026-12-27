// The page on show writes to the background now and then, as a password manager's script does.
setInterval(() => chrome.runtime.sendMessage('page').catch(() => {}), 1000);
