import test from 'node:test';
import assert from 'node:assert/strict';
import { createUnsavedEdits } from '../src/js/unsaved-edits.js';

const run = (key, write) => write();
const broken = async () => { throw new Error('disk full'); };

test('a failed edit blocks the restart each time until it is written', async () => {
  const edits = createUnsavedEdits();
  let disk = false;
  const written = [];
  const write = async () => { if (!disk) throw new Error('disk full'); written.push('title'); };
  edits.failed('a', edits.mark(), write);
  assert.equal(await edits.retry(run), false);
  assert.equal(await edits.retry(run), false, 'asking twice does not let it through');
  disk = true;
  assert.equal(await edits.retry(run), true);
  assert.equal(await edits.retry(run), true);
  assert.deepEqual(written, ['title'], 'written once');
});

test('an edit made after the failure replaces it, one made before does not', async () => {
  const edits = createUnsavedEdits();
  const first = edits.mark();
  const queued = edits.mark();
  edits.failed('a', first, broken);
  edits.saved('a', queued);
  assert.equal(await edits.retry(run), false, 'the queued edit changed something else');
  edits.saved('b', edits.mark());
  assert.equal(await edits.retry(run), false, 'another key');
  edits.saved('a', edits.mark());
  assert.equal(await edits.retry(run), true);
});

test('failed edits are written in the order they were made', async () => {
  const edits = createUnsavedEdits();
  const [one, two] = [edits.mark(), edits.mark()];
  const written = [];
  edits.failed('b', two, async () => { written.push(2); });
  edits.failed('a', one, async () => { written.push(1); });
  assert.equal(await edits.retry(run), true);
  assert.deepEqual(written, [1, 2]);
});

test('a newer title that is written on a retry replaces the older one that fails again', async () => {
  const edits = createUnsavedEdits();
  const title = { part: 'title', whole: true };
  let file = '';
  let brokenA = true;
  const [a, b] = [edits.mark(), edits.mark()];
  edits.failed('k', a, async () => { if (brokenA) throw new Error('disk full'); file = 'A'; }, title);
  edits.failed('k', b, async () => { file = 'B'; }, title);
  assert.equal(await edits.retry(run), true, 'A does not matter any more');
  brokenA = false;
  await edits.retry(run);
  assert.equal(file, 'B');
});

test('an edit written while a retry is under way is not overwritten by the failed one', async () => {
  const edits = createUnsavedEdits();
  let file = '';
  let go;
  edits.failed('x', edits.mark(), () => new Promise(r => { go = r; }));
  edits.failed('k', edits.mark(), async () => { file = 'old'; }, { part: 'title', whole: true });
  const retried = edits.retry(run);
  await Promise.resolve();
  file = 'new';
  edits.saved('k', edits.mark(), { part: 'title', whole: true });
  go();
  assert.equal(await retried, true);
  assert.equal(file, 'new');
});

test('two retries at once write each edit once', async () => {
  const edits = createUnsavedEdits();
  let writes = 0;
  edits.failed('k', edits.mark(), async () => { writes += 1; });
  assert.deepEqual(await Promise.all([edits.retry(run), edits.retry(run)]), [true, true]);
  assert.equal(writes, 1);
});

test('only an edit of the same part replaces a failed one', async () => {
  const edits = createUnsavedEdits();
  let title = '';
  edits.failed('k', edits.mark(), async () => { title = 'kept'; }, { part: 'long.title', whole: true });
  edits.saved('k', edits.mark(), { part: 'icon', whole: true });
  edits.saved('k', edits.mark(), { part: 'long.icon', whole: true });
  assert.equal(await edits.retry(run), true);
  assert.equal(title, 'kept');
  edits.failed('k', edits.mark(), broken, { part: 'long.title', whole: true });
  edits.saved('k', edits.mark(), { part: 'long', whole: true });
  assert.equal(await edits.retry(run), true, 'removing the long press removes its title');
});

test('forgotten edits are not written', async () => {
  const edits = createUnsavedEdits();
  edits.failed('app:a\0k', edits.mark(), broken);
  edits.failed('common\0k', edits.mark(), broken);
  edits.forget(key => key.startsWith('app:a\0'));
  assert.equal(await edits.retry(run), false);
  edits.forget();
  assert.equal(await edits.retry(run), true);
});

test('a shortcut recorded again replaces the one that failed while it was being made', async () => {
  const edits = createUnsavedEdits();
  let key = '';
  const first = edits.mark();
  const second = edits.mark();
  edits.failed('k', first, async () => { key = 'A'; }, { part: 'press', sets: 'shortcut' });
  key = 'B';
  edits.saved('k', second, { part: 'press', sets: 'shortcut' });
  assert.equal(await edits.retry(run), true);
  assert.equal(key, 'B');
});

test('a shortcut leaves a failed edit of something else in the same action', async () => {
  const edits = createUnsavedEdits();
  let hold = false;
  const first = edits.mark();
  const second = edits.mark();
  edits.failed('k', first, async () => { hold = true; }, { part: 'press' });
  edits.saved('k', second, { part: 'press', sets: 'shortcut' });
  assert.equal(await edits.retry(run), true);
  assert.equal(hold, true);
});

test('a title typed after emptying title and icon failed is not emptied by it', async () => {
  const edits = createUnsavedEdits();
  let title = 'old';
  edits.failed('k', edits.mark(), async () => { title = ''; }, { part: ['title', 'icon'], whole: true });
  title = 'new';
  edits.saved('k', edits.mark(), { part: 'title', whole: true });
  assert.equal(await edits.retry(run), true);
  assert.equal(title, 'new');
});

test('emptying title and icon replaces a failed edit of either', async () => {
  const edits = createUnsavedEdits();
  let icon = null;
  edits.failed('k', edits.mark(), async () => { icon = 'pen'; }, { part: 'long.icon', whole: true });
  edits.saved('k', edits.mark(), { part: ['long.title', 'long.icon'], whole: true });
  assert.equal(await edits.retry(run), true);
  assert.equal(icon, null);
});

test('a title that failed does not come back once emptying it failed too and an icon was chosen', async () => {
  for (const at of ['', 'long.']) {
    const edits = createUnsavedEdits();
    let title = 'A';
    edits.failed('k', edits.mark(), async () => { title = 'B'; }, { part: `${at}title`, whole: true });
    edits.failed('k', edits.mark(), async () => { title = ''; }, { part: [`${at}title`, `${at}icon`], whole: true });
    edits.saved('k', edits.mark(), { part: `${at}icon`, whole: true });
    assert.equal(await edits.retry(run), true);
    assert.notEqual(title, 'B');
  }
});

test('a title that fails after emptying did leaves the icon to be emptied', async () => {
  const edits = createUnsavedEdits();
  const file = { title: 'A', icon: 'pen' };
  edits.failed('k', edits.mark(), async () => { file.title = ''; file.icon = null; }, { part: ['title', 'icon'], whole: true });
  edits.failed('k', edits.mark(), async () => { file.title = 'C'; }, { part: 'title', whole: true });
  assert.equal(await edits.retry(run), true);
  assert.deepEqual(file, { title: 'C', icon: null });
});

test('it can be asked whether something of a key could not be written', async () => {
  const edits = createUnsavedEdits();
  edits.failed('a', edits.mark(), broken, { part: 'press', whole: true });
  assert.ok(edits.has('a'));
  assert.ok(!edits.has('b'));
  edits.saved('a', edits.mark(), { part: ['long'], whole: true });
  assert.ok(edits.has('a'), 'only the long press was replaced');
  edits.saved('a', edits.mark(), { part: ['title', 'icon', 'press'], whole: true });
  assert.ok(!edits.has('a'));
});
