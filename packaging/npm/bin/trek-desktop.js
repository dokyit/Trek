#!/usr/bin/env node
// Install Trek (https://trekdesktop.com), the desktop app for coding agents.
//
//   npx trek-desktop               the latest release
//   npx trek-desktop --dry-run     say what it would do
//   npx trek-desktop --help
//
// This package holds no app. It runs the same installer as trekdesktop.com does, shipped inside
// it: install.sh on macOS and Linux, install.ps1 on Windows (site/ in github.com/dokyit/Trek).
// Those download Trek from the GitHub release, check its SHA-256 and install it: Trek.app into
// /Applications, the AppImage into ~/.local/bin, or the Windows installer for this user.
// Options pass through: --version <x.y.z>, --dir <folder>, --dry-run, --force, and --deb on Linux.
'use strict';

const { spawnSync } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');

const args = process.argv.slice(2);
const here = path.join(__dirname, '..');

function run(command, commandArgs) {
  const result = spawnSync(command, commandArgs, { stdio: 'inherit' });
  if (result.error) {
    console.error(`trek-desktop: couldn't run ${command}: ${result.error.message}`);
    return 1;
  }
  return result.status === null ? 1 : result.status;
}

if (process.platform === 'win32') {
  const script = path.join(here, 'install.ps1');
  // install.ps1 takes PowerShell's parameter style; map the shared options onto it.
  const map = { '--version': '-Version', '--dir': '-Dir', '--dry-run': '-DryRun', '--force': '-Force' };
  const psArgs = [];
  for (const arg of args) {
    const [name, value] = arg.startsWith('--') && arg.includes('=') ? arg.split(/=(.*)/s) : [arg];
    if (name === '-h' || name === '--help') {
      console.log('npx trek-desktop [--version <x.y.z>] [--dir <folder>] [--dry-run] [--force]');
      process.exit(0);
    }
    psArgs.push(map[name] || name);
    if (value !== undefined) psArgs.push(value);
  }
  const shell = ['pwsh.exe', 'powershell.exe'].find((exe) => spawnSync(exe, ['-NoProfile', '-Command', 'exit 0']).status === 0);
  if (!shell) {
    console.error('trek-desktop: needs PowerShell to run the installer');
    process.exit(1);
  }
  process.exit(run(shell, ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', script, ...psArgs]));
} else if (process.platform === 'darwin' || process.platform === 'linux') {
  const script = path.join(here, 'install.sh');
  if (!fs.existsSync(script)) {
    console.error('trek-desktop: install.sh is missing from this package; reinstall it');
    process.exit(1);
  }
  process.exit(run('/bin/sh', [script, ...args]));
} else {
  console.error(`trek-desktop: there's no Trek build for ${process.platform} (there are macOS, Windows and Linux builds)`);
  process.exit(1);
}
