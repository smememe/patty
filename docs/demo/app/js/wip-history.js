// What can be taken back with ⌘Z / Ctrl+Z on the WIP page, step by step, and put forward again. Kept in memory only.
//
// A change is not announced: `settle` compares what is there with what was there before, and is called when the next action
// begins. So a drag, a pinch or a run of typing is one step, whatever it is made of.
// What is not to be taken back (another shape, tone or picture) is passed over with `rebase`.

const LIMIT = 100;

/** The groups of a state that differ, each one a value of its own: a step puts back only what it changed. */
const changed = (a, b) => Object.keys(b).filter(k => JSON.stringify(a[k]) !== JSON.stringify(b[k]));
const only = (state, keys) => Object.fromEntries(keys.map(k => [k, state[k]]));

export function createHistory(limit = LIMIT) {
  let base = null;
  let past = [];
  let future = [];
  return {
    /** Takes `now` as it is, without a step. */
    rebase(now) { base = now; },
    /** Makes a step of what changed since the last time. */
    settle(now) {
      const keys = base === null ? [] : changed(base, now);
      if (keys.length) {
        past = [...past, { before: only(base, keys), after: only(now, keys) }].slice(-limit);
        future = [];
      }
      base = now;
    },
    /** The groups to put back as they were, or null when there is no step. */
    undo() {
      const step = past.at(-1);
      if (!step) return null;
      past = past.slice(0, -1);
      future = [...future, step];
      return step.before;
    },
    redo() {
      const step = future.at(-1);
      if (!step) return null;
      future = future.slice(0, -1);
      past = [...past, step];
      return step.after;
    },
    /** Forgets the steps of one group: what they belong to is gone. */
    forget(key) {
      const rest = steps => steps
        .map(({ before, after }) => {
          const keys = Object.keys(after).filter(k => k !== key);
          return { before: only(before, keys), after: only(after, keys) };
        })
        .filter(s => Object.keys(s.after).length);
      past = rest(past);
      future = rest(future);
    },
  };
}
