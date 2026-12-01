// The installers trekdesktop.com serves (site/install.sh, site/install.ps1) and the licence, copied
// in before `npm pack` or `npm publish` so the package runs exactly what the site does.
'use strict';
const fs = require('node:fs');
const path = require('node:path');

const pkg = path.join(__dirname, '..');
const repo = path.join(pkg, '..', '..');
for (const [from, to] of [
  ['site/install.sh', 'install.sh'],
  ['site/install.ps1', 'install.ps1'],
  ['LICENSE', 'LICENSE'],
]) {
  fs.copyFileSync(path.join(repo, from), path.join(pkg, to));
}
fs.chmodSync(path.join(pkg, 'install.sh'), 0o755);
