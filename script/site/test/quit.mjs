// Quitting a browser a test started. Chrome goes on writing to its profile while it quits, so the
// folder is removed once the process is gone, and the test waits for that: anything left to run
// after a test ends fails it (or the next one).

import { rm } from 'node:fs/promises';

/** End `child` (a browser with `profile` as its user data folder) and remove the folder. */
export async function quit(child, profile) {
  // No `pid`: it never started, so it never ends either.
  if (child.pid && child.exitCode === null && child.signalCode === null) {
    const gone = new Promise((ok) => child.once('exit', ok));
    child.kill();
    const timer = setTimeout(() => child.kill('SIGKILL'), 5000);
    await gone;
    clearTimeout(timer);
  }
  // Google's updater, which Chrome starts after some twenty seconds, outlives it by minutes with
  // Chrome's own output open: let go of it, or the test's process waits for the updater.
  child.stdout?.destroy();
  child.stderr?.destroy();
  // Its helper processes can outlive it by a moment: tried again for about five seconds.
  await rm(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }).catch((e) => {
    console.warn(`${profile} is left for the system to clear: ${e.message}`);
  });
}
