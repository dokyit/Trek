// The IndexNow script's wait (indexnow.py beside this file). The script runs on Linux only, in
// .github/workflows/indexnow.yml, so Windows, where Python's command differs, skips it.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

test('indexnow.py gives every page its look before the wait ends', { skip: process.platform === 'win32' }, () => {
  const file = fileURLToPath(new URL('./indexnow.py', import.meta.url));
  const run = spawnSync('python3', [file], { encoding: 'utf8', timeout: 60_000 });
  assert.equal(run.status, 0, run.error?.message ?? run.stderr);
});
