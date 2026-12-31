// Keeps the keyboard inside the dialog on top: everything behind it is inert until it closes.

/** The dialog that can be used now: the cover, then the confirmation, then the last one open, as they are stacked. */
export function topModal(modals) {
  const open = modals.filter(m => !m.hidden);
  return ['wip-cover', 'confirm-modal'].map(id => open.find(m => m.id === id)).find(Boolean) ?? open.at(-1) ?? null;
}

/** Follows the dialogs among the children of `body`; `onClosed` runs when the last one closes. Menus and toasts are left alone: dialogs use them too. */
export function watchModals(body, onClosed = () => {}) {
  const modals = [...body.querySelectorAll(':scope > .modal-backdrop')];
  const page = [...body.querySelectorAll(':scope > :is(aside, header, .workspace)')];
  const doc = body.ownerDocument;
  /** Where the keyboard was when each dialog opened. */
  const openers = new Map();
  let current = null;
  const layerOf = node => modals.find(m => m.contains(node)) ?? null;

  // Some dialogs take the focus themselves as they open.
  doc.addEventListener('focusin', e => {
    const layer = layerOf(e.target);
    const from = e.relatedTarget;
    if (layer && layer !== current && from && layerOf(from) !== layer) openers.set(layer, from);
  });

  const update = () => {
    const top = topModal(modals);
    if (top === current) return;
    const before = current;
    current = top;
    const active = doc.activeElement;
    if (top && !top.contains(active) && active !== body && before?.hidden !== true) openers.set(top, active);
    for (const el of page) el.inert = top !== null;
    // Not the hidden ones: they take the focus as soon as they open.
    for (const m of modals) m.inert = !m.hidden && m !== top;
    if (before?.hidden) {
      const back = openers.get(before);
      openers.delete(before);
      if (back?.isConnected && layerOf(back) === top) back.focus({ preventScroll: true });
    }
    if (top && !top.contains(doc.activeElement)) top.querySelector('.modal')?.focus({ preventScroll: true });
    if (!top) onClosed();
  };
  for (const m of modals) m.querySelector('.modal')?.setAttribute('tabindex', '-1');
  const observer = new MutationObserver(update);
  for (const m of modals) observer.observe(m, { attributes: true, attributeFilter: ['hidden'] });
  update();
}
