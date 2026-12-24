/** Once a day is enough; the app often stays open for weeks. */
const DAY_MS = 24 * 60 * 60 * 1000;
/** Looked at this often, so a sleeping computer catches up and a failed check is tried again. */
const TICK_MS = 60 * 60 * 1000;

/**
 * Checks for a new version now and then once a day, without telling anyone about failures.
 * `onInfo` gets every answer. Returns a function that stops it.
 */
export function startUpdateChecks({ check, onInfo, now = Date.now, setTimer = setInterval, clearTimer = clearInterval }) {
  let checkedAt = null;
  let busy = false;
  const tick = async () => {
    if (busy || (checkedAt !== null && now() - checkedAt < DAY_MS)) return;
    busy = true;
    try {
      const info = await check();
      checkedAt = now();
      onInfo(info);
    } catch (e) {
      console.warn('update check failed:', e);
    } finally {
      busy = false;
    }
  };
  const timer = setTimer(tick, TICK_MS);
  tick();
  return () => clearTimer(timer);
}
