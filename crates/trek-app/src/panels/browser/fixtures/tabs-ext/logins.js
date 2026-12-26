// Made-up logins, by site.
const LOGINS = { '127.0.0.1': 'ada@example.com', localhost: 'grace@example.com' };
const loginFor = (tab) => { try { return LOGINS[new URL(tab.url).hostname] || ''; } catch { return ''; } };
