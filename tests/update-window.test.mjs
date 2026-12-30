import test from 'node:test';
import assert from 'node:assert/strict';
import { sizeText, updateWindow } from '../src/js/update-window.js';

function fakeModal() {
  const parts = new Map();
  const part = name => {
    if (!parts.has(name)) {
      const on = {};
      parts.set(name, {
        hidden: false, textContent: '', disabled: false, focused: 0,
        addEventListener: (type, fn) => { on[type] = fn; },
        removeAttribute(key) { delete this[key]; },
        focus() { this.focused++; },
        click: () => on.click(),
      });
    }
    return parts.get(name);
  };
  return { hidden: true, part, querySelector: q => part(q.match(/"(.+)"/)[1]) };
}

const settled = () => new Promise(setImmediate);

function setup(over = {}) {
  const calls = [];
  const modal = fakeModal();
  const call = name => async (...args) => { calls.push([name, ...args].join(' ')); };
  let attempt = 0;
  const win = updateWindow(modal, { start: call('start'), cancel: call('cancel'), install: call('install'), openPage: call('page'), newAttempt: () => ++attempt, ...over });
  const buttons = () => ['cancel', 'later', 'update', 'restart', 'page', 'close'].filter(n => !modal.part(n).hidden);
  const step = e => win.step({ attempt, ...e });
  return { calls, modal, win, buttons, step };
}

test('sizes are in MB, with the whole when it is known', () => {
  assert.equal(sizeText(12_340_000, 24_000_000), '12.3 / 24.0MB');
  assert.equal(sizeText(12_340_000, null), '12.3MB');
});

test('downloads, then restarts into the new version', async () => {
  const { calls, modal, win, buttons, step } = setup();
  win.open('v0.2.0');
  assert.equal(modal.hidden, false);
  assert.deepEqual(buttons(), ['cancel']);
  step({ state: 'downloading', version: '0.2.0', received: 5_000_000, total: 10_000_000 });
  assert.equal(modal.part('bar').value, 5_000_000);
  assert.equal(modal.part('size').textContent, '5.0 / 10.0MB');
  step({ state: 'ready', version: '0.2.0' });
  assert.equal(modal.part('text').textContent, 'ダウンロード完了');
  assert.deepEqual(buttons(), ['later', 'restart']);
  modal.part('restart').click();
  await settled();
  assert.equal(modal.part('restart').disabled, true);
  win.close();
  assert.equal(modal.hidden, false, 'stays while the app is replaced');
  step({ state: 'kept', saved: true });
  assert.deepEqual(buttons(), ['later', 'restart']);
  assert.equal(modal.part('restart').disabled, false);
  modal.part('restart').click();
  await settled();
  step({ state: 'kept', saved: false });
  assert.match(modal.part('text').textContent, /保存できません/);
  assert.deepEqual(buttons(), ['later', 'restart']);
  assert.deepEqual(calls, ['start 1 v0.2.0', 'install 1', 'install 1']);
});

test('shows the version that really comes down', () => {
  const { modal, win, step } = setup();
  win.open('v0.2.0');
  assert.equal(modal.part('title').textContent, 'Patty v0.2.0');
  step({ state: 'ready', version: '0.3.0' });
  assert.equal(modal.part('title').textContent, 'Patty v0.3.0');
});

test('calling it off stops the download, and its late news does not reach the next one', () => {
  const { calls, modal, win, buttons } = setup();
  win.open('v0.2.0');
  modal.part('cancel').click();
  win.step({ attempt: 1, state: 'failed', error: 'late' });
  assert.equal(modal.hidden, true);
  win.open('v0.2.0');
  win.step({ attempt: 1, state: 'ready', version: '0.2.0' });
  assert.deepEqual(buttons(), ['cancel']);
  win.step({ attempt: 2, state: 'ready', version: '0.2.0' });
  assert.deepEqual(buttons(), ['later', 'restart']);
  assert.deepEqual(calls, ['start 1 v0.2.0', 'cancel 1', 'start 2 v0.2.0']);
});

test('a failure offers the page; closing after the download does not cancel it', async () => {
  const { calls, modal, win, buttons, step } = setup();
  win.open('v0.2.0');
  step({ state: 'failed', error: 'だめ' });
  assert.equal(modal.part('text').textContent, 'だめ');
  assert.deepEqual(buttons(), ['page', 'close']);
  modal.part('page').click();
  win.open('v0.2.0');
  step({ state: 'ready', version: '0.2.0' });
  modal.part('later').click();
  assert.deepEqual(calls, ['start 1 v0.2.0', 'page', 'start 2 v0.2.0']);

  const broken = setup({ start: async () => { throw new Error('no app'); } });
  broken.win.open('v0.2.0');
  await new Promise(r => setImmediate(r));
  assert.deepEqual(broken.buttons(), ['page', 'close']);
});

test('a copy that cannot be replaced says what to do', () => {
  const { modal, win, buttons, step } = setup();
  win.open('v0.2.0');
  step({ state: 'blocked', reason: '移す', page: false });
  assert.equal(modal.part('text').textContent, '移す');
  assert.equal(modal.part('bar').hidden, true);
  assert.deepEqual(buttons(), ['close']);
  modal.part('close').click();
  win.open('v0.2.0');
  step({ state: 'blocked', reason: 'ページ', page: true });
  assert.deepEqual(buttons(), ['page', 'close']);
});

test('a critical update is offered first and downloads only when asked', () => {
  const { calls, modal, win, buttons } = setup();
  win.offer('v0.2.0');
  assert.equal(modal.hidden, false);
  assert.deepEqual(buttons(), ['later', 'update']);
  assert.equal(modal.part('bar').hidden, true);
  assert.deepEqual(calls, []);
  modal.part('later').click();
  assert.equal(modal.hidden, true);
  assert.deepEqual(calls, [], 'nothing to call off');
  win.offer('v0.2.0');
  modal.part('update').click();
  assert.deepEqual(buttons(), ['cancel']);
  assert.equal(modal.part('bar').hidden, false);
  assert.deepEqual(calls, ['start 1 v0.2.0']);
});

test('a failed installation can be tried again without another download', async () => {
  const { calls, win, modal, buttons, step } = setup();
  win.open('v0.2.0');
  step({ state: 'ready', version: '0.2.0' });
  modal.part('restart').click();
  await settled();
  step({ state: 'failed', error: 'だめ' });
  assert.deepEqual(buttons(), ['restart', 'page', 'close']);
  assert.equal(modal.part('restart').disabled, false);
  modal.part('restart').click();
  await settled();
  assert.deepEqual(calls, ['start 1 v0.2.0', 'install 1', 'install 1']);
});

test('tells whether a critical update was really offered', () => {
  const { win } = setup();
  win.open('v0.2.0');
  assert.equal(win.offer('v0.2.0'), false);
  win.close();
  assert.equal(win.offer('v0.2.0'), true);
});

test('restarting waits for the answer, and stays ready when it is no', async () => {
  let answer;
  let asked = 0;
  const { calls, modal, win, buttons, step } = setup({ mayRestart: () => { asked++; return new Promise(resolve => { answer = resolve; }); } });
  win.open('v0.2.0');
  step({ state: 'ready', version: '0.2.0' });
  assert.equal(asked, 0, 'the download does not ask');
  modal.part('restart').click();
  modal.part('restart').click();
  assert.equal(asked, 1);
  answer(false);
  await settled();
  assert.deepEqual([buttons(), modal.part('restart').disabled], [['later', 'restart'], false]);
  assert.equal(calls.some(c => c.startsWith('install')), false);
  modal.part('restart').click();
  answer(true);
  await settled();
  assert.equal(calls.at(-1), 'install 1');
});
