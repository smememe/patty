import { isImeKey } from './keys.js?v=46188eed';
import { typesText } from './undo.js?v=46188eed';

const CODE_OF = { '=': 'Equal', '+': 'Equal', '-': 'Minus', 0: 'Digit0' };

/** Keys sent by other software (key remappers, left-hand devices) may come without their place on the keyboard. */
function codeOf(e) {
  if (e.code) return e.code;
  return /^[a-z]$/i.test(e.key) ? `Key${e.key.toUpperCase()}` : CODE_OF[e.key] ?? e.key;
}

/**
 * Windows (WebView2) keeps browser shortcuts: print, find, reload, zoom, back. They make no sense in
 * an app with a fixed window, so they are swallowed here. The shortcut recorder listens in the capture
 * phase and stops the event first, so recording Ctrl+P etc. still works; editing keys (copy, paste…)
 * are not touched. Every window needs it: a reload of the WIP page would lose the picture.
 * On macOS too, the menu of a right click offers a reload: only text fields keep theirs, for copy and paste.
 */
export function blockBrowserKeys(isMacos) {
  const CTRL_KEYS = new Set(['KeyP', 'KeyF', 'KeyG', 'KeyR', 'KeyU', 'KeyJ', 'KeyH', 'Equal', 'Minus', 'Digit0', 'NumpadAdd', 'NumpadSubtract', 'Numpad0']);
  const PLAIN_KEYS = new Set(['F3', 'F5', 'F7', 'BrowserBack', 'BrowserForward', 'BrowserRefresh']);
  window.addEventListener('keydown', e => {
    // F7, Ctrl+U and Ctrl+P convert what is being typed in Japanese.
    if (isMacos() || isImeKey(e)) return;
    const ctrl = e.ctrlKey && !e.altKey && !e.metaKey;
    const code = codeOf(e);
    const block = (ctrl && CTRL_KEYS.has(code))
      || PLAIN_KEYS.has(code)
      || (e.altKey && (code === 'ArrowLeft' || code === 'ArrowRight'));
    if (block) e.preventDefault();
  });
  window.addEventListener('contextmenu', e => {
    if (!typesText(e.target)) e.preventDefault();
  });
  // Ctrl + mouse wheel would zoom the whole window.
  window.addEventListener('wheel', e => {
    if (!isMacos() && e.ctrlKey) e.preventDefault();
  }, { passive: false });
}
