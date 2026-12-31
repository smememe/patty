// What to tell about the firmware of the connected FM-1. The backend decides which (lcd.rs).

import { tr } from './i18n.js?v=46188eed';

const NOTICES = {
  old: { text: tr('新しいファームウェアがあります'), page: true },
  stock: { text: tr('Patty専用改造ファームウェアが必要です'), page: true },
  // Ours must not be written over this one, so its page is not offered.
  unsupported: { text: tr('このFM-1には対応していません'), page: false },
};

/**
 * The notice for the device shown, or null.
 * `name`: the firmware, such as FM-1_051. `closed`: the one closed since the app opened. `skipped`: the one closed for good.
 */
export function firmwareNotice({ kind, name, layoutId, closed = null, skipped = null }) {
  if (layoutId !== 'fm1' || !Object.hasOwn(NOTICES, kind ?? '') || name === closed || name === skipped) return null;
  return NOTICES[kind];
}

/** An FM-1 that works is not mentioned again; one that does not is, the next time the app opens. */
export const staysClosed = kind => kind === 'old';
