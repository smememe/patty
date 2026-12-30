// The one change that can be taken back with ⌘Z / Ctrl+Z, and put forward again. Kept in memory
// only, so it is gone when Patty quits. Each window keeps its own.
//
// state        | a change that counts | undo         | redo         | any other change
// empty        | undoable             | -            | -            | empty
// undoable     | undoable (replaces)  | -> redoable  | -            | empty
// redoable     | undoable (replaces)  | -            | -> undoable  | empty
//
// "Any other change" empties it because taking the old change back afterwards would also undo
// what was edited since.

/** `entry` is whatever the caller needs to put `before` or `after` back; it is not looked into. */
export function createUndo() {
  let state = 'empty';
  let entry = null;
  return {
    get state() { return state; },
    /** A change that counts was made. */
    record(next) { entry = next; state = 'undoable'; },
    /** Something else was changed. */
    clear() { entry = null; state = 'empty'; },
    /** The entry whose `before` is to be put back, or null when there is nothing to undo. */
    takeUndo() {
      if (state !== 'undoable') return null;
      state = 'redoable';
      return entry;
    },
    /** The entry whose `after` is to be put back, or null when there is nothing to redo. */
    takeRedo() {
      if (state !== 'redoable') return null;
      state = 'undoable';
      return entry;
    },
  };
}

/**
 * 'undo', 'redo' or null for a keydown. macOS: ⌘Z and ⇧⌘Z. Windows: Ctrl+Z, Ctrl+Shift+Z and Ctrl+Y.
 * `e.key` and not `e.code`, so the key that types "z" on the layout in use is the one.
 * A held key repeats: the caller acts on the first keydown only (`e.repeat`).
 */
export function undoKey(e, isMacos) {
  if (e.altKey) return null;
  const main = isMacos ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  if (!main) return null;
  const key = String(e.key ?? '').toLowerCase();
  if (key === 'z') return e.shiftKey ? 'redo' : 'undo';
  if (key === 'y' && !isMacos && !e.shiftKey) return 'redo';
  return null;
}

/** Whether a keydown is ⌘ (macOS) or Ctrl (Windows) with `letter` and nothing else. */
function isCommandKey(e, isMacos, letter) {
  if (e.altKey || e.shiftKey) return false;
  const main = isMacos ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  return main && String(e.key ?? '').toLowerCase() === letter;
}

export const isCopyKey = (e, isMacos) => isCommandKey(e, isMacos, 'c');
export const isCutKey = (e, isMacos) => isCommandKey(e, isMacos, 'x');

const TYPED_INPUTS = new Set(['text', 'search', 'number', 'url', 'email', 'tel', 'password', '']);

/** Whether the keys go to text being typed there: its own undo is the one that must run. */
export function typesText(target) {
  if (!target) return false;
  if (target.isContentEditable) return true;
  const tag = String(target.tagName ?? '').toLowerCase();
  if (tag === 'textarea') return !target.readOnly && !target.disabled;
  if (tag !== 'input') return false;
  if (target.readOnly || target.disabled) return false;
  return TYPED_INPUTS.has(String(target.type ?? '').toLowerCase());
}

/** Whether saving `after` in place of `before` took an action away (the tap one or the long-press one). */
export function dropsAction(before, after) {
  return ['press', 'longPress'].some(slot => !!before?.[slot] && !after?.[slot]);
}

/** The actions (the tap one, the long-press one) that differ between `before` and `after`. */
export function changedSlots(before, after) {
  const of = (b, slot) => JSON.stringify([b?.[slot] ?? null, b?.[`${slot}Draft`] ?? null]);
  return ['press', 'longPress'].filter(slot => of(before, slot) !== of(after, slot));
}

/** Whether a picture of `before` is gone from its place in `after` (removed, or another took its place). One more at the end loses nothing. */
export function losesPicture(before, after) {
  return after.length < before.length || before.some((url, i) => after[i] !== url);
}
