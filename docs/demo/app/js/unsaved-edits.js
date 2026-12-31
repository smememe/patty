// Edits that could not be written, kept so that an update can write them before it restarts the app.

/**
 * An edit that reaches the file replaces the failed ones it makes pointless: those of the same key
 * and the same part of it (its title, its icon…), made before it, which the user saw fail and did
 * again. An edit that is `whole` (it sets its part without looking at what was there) replaces them
 * even when it was made before they failed, and so does one that `sets` the same thing in its part.
 * Failed edits are tried again in the order they were made.
 */
export function createUnsavedEdits() {
  let clock = 0;
  let edits = [];
  let running = null;

  const saved = (key, madeAt, { part, whole = false, sets } = {}) => {
    const replaces = e => whole || (sets !== undefined && sets === e.sets);
    const covers = e => part === undefined
      || [part].flat().some(p => [e.part ?? []].flat().some(q => p === q || p === q.split('.')[0]));
    edits = edits.filter(e => e.key !== key || !covers(e) || e.madeAt >= madeAt || (!replaces(e) && e.failedAt >= madeAt));
  };
  const retryAll = async run => {
    for (const edit of [...edits].sort((a, b) => a.madeAt - b.madeAt)) {
      // Asked again when its turn comes: a newer edit may have been written meanwhile.
      const waiting = () => edits.includes(edit);
      if (!waiting()) continue;
      try {
        await run(edit.key, async () => {
          if (!waiting()) return;
          await edit.write();
          edits = edits.filter(e => e !== edit);
          saved(edit.key, edit.madeAt, edit);
        });
      } catch (e) {
        console.error('could not save again:', e);
      }
    }
    return edits.length === 0;
  };

  return {
    /** Call when an edit is made; pass the result to `failed` or `saved`. */
    mark: () => ++clock,
    /** `part` is what the edit changes: 'title', or 'long.title' for a part of 'long'; a list for more than one. */
    failed(key, madeAt, write, { part, whole = false, sets } = {}) {
      // One that sets all that an older one did takes its place now: written later in part by
      // another edit, it would leave the older one to come back.
      const parts = [part ?? []].flat();
      const within = e => e.part !== undefined && [e.part].flat().every(q => parts.some(p => p === q || p === q.split('.')[0]));
      if (whole) edits = edits.filter(e => e.key !== key || e.madeAt >= madeAt || !within(e));
      edits.push({ key, madeAt, failedAt: clock, write, part, whole, sets });
    },
    saved,
    /** Whether something of `key` could not be written. */
    has: key => edits.some(e => e.key === key),
    /** What the edits belonged to is gone. */
    forget(matches = () => true) {
      edits = edits.filter(e => !matches(e.key));
    },
    /** Resolves to whether nothing is left unsaved. `run(key, write)` writes one edit. One at a time. */
    retry(run) {
      running ??= retryAll(run).finally(() => { running = null; });
      return running;
    },
  };
}
