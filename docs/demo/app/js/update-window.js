import { tr } from './i18n.js?v=57e61ce6';

const MB = 1000 * 1000;

/** "12.3 / 24.0MB"; only what came in when the size is not known. */
export function sizeText(received, total) {
  const mb = n => (n / MB).toFixed(1);
  return total ? `${mb(received)} / ${mb(total)}MB` : `${mb(received)}MB`;
}

/**
 * The window that downloads the new version and restarts into it.
 * `start(attempt, version)`, `cancel(attempt)` and `install(attempt)` go to the app, which answers
 * through `step` with the number it was given. `mayRestart` resolves to false when the user would rather not yet.
 */
export function updateWindow(modal, { start, cancel, install, openPage, mayRestart = async () => true, newAttempt = Date.now }) {
  const $ = name => modal.querySelector(`[data-update="${name}"]`);
  let state = 'closed';
  let version = '';
  /** The download shown now; what the app tells about another one is dropped. */
  let attempt = 0;

  const show = (next, text, buttons) => {
    state = next;
    $('text').textContent = text;
    const still = ['failed', 'offered', 'blocked'].includes(next);
    $('bar').hidden = still;
    $('size').hidden = still;
    for (const name of ['cancel', 'later', 'update', 'restart', 'page', 'close']) $(name).hidden = !buttons.includes(name);
    $('restart').disabled = next === 'installing';
    if (next === 'ready') $('restart').focus();
  };
  /** The version that comes down may be newer than the one that was found before. */
  const showVersion = v => {
    version = v;
    $('title').textContent = `Patty v${v.replace(/^v/, '')}`;
  };
  const progress = (received, total) => {
    const bar = $('bar');
    if (total) {
      bar.max = total;
      bar.value = received;
    } else {
      bar.removeAttribute('value');
    }
    $('size').textContent = received ? sizeText(received, total) : '';
  };
  const close = () => {
    if (state === 'closed' || state === 'installing') return;
    if (state === 'downloading') cancel(attempt);
    state = 'closed';
    modal.hidden = true;
  };
  const ready = text => show('ready', text, ['later', 'restart']);
  /** The download is still there after a failed installation, so that can be tried again. */
  const fail = text => show('failed', text, state === 'installing' ? ['close', 'page', 'restart'] : ['close', 'page']);
  const run = async fn => {
    const mine = attempt;
    try { await fn(); } catch (e) { if (state !== 'closed' && mine === attempt) fail(String(e)); }
  };

  const download = () => {
    attempt = newAttempt();
    show('downloading', tr('ダウンロード中…'), ['cancel']);
    progress(0, null);
    run(() => start(attempt, version));
  };
  const appear = v => {
    modal.hidden = false;
    showVersion(v);
  };

  $('update').addEventListener('click', download);
  $('cancel').addEventListener('click', close);
  $('later').addEventListener('click', close);
  $('close').addEventListener('click', close);
  $('page').addEventListener('click', () => { close(); openPage(); });
  let asking = false;
  $('restart').addEventListener('click', async () => {
    if (asking) return;
    asking = true;
    const goes = await mayRestart().finally(() => { asking = false; });
    if (!goes || state === 'closed') return;
    show('installing', tr('更新中…'), ['restart']);
    run(() => install(attempt));
  });

  return {
    open(v) {
      if (!modal.hidden && state !== 'offered') return;
      appear(v);
      download();
    },
    /** Comes up by itself for a critical update; nothing is downloaded until the user says so. Returns whether it did. */
    offer(v) {
      if (!modal.hidden) return false;
      appear(v);
      show('offered', tr('重要なアップデートがあります'), ['later', 'update']);
      return true;
    },
    close,
    step(e) {
      if (state === 'closed' || state === 'offered' || e.attempt !== attempt) return;
      if (state === 'downloading') {
        if (e.version) showVersion(e.version);
        if (e.state === 'downloading') progress(e.received, e.total);
        if (e.state === 'ready') ready(tr('ダウンロード完了'));
        if (e.state === 'blocked') show('blocked', e.reason, e.page ? ['close', 'page'] : ['close']);
      }
      if (e.state === 'failed') fail(e.error);
      // It did not restart: a picture is being saved, or something could not be.
      if (e.state === 'kept' && state === 'installing') ready(e.saved ? tr('ダウンロード完了') : tr('保存できませんでした'));
    },
  };
}
