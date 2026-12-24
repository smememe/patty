import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { IMAGE_TOO_LARGE, IMAGE_UNREADABLE, checkedImageSize } from '../src/js/image-limits.js';
import { workSize } from '../src/js/wip-limits.js';
import { WIP_SHAPES } from '../src/js/wip.js';
import { spotBounds } from '../src/js/wip-parts.js';
import { WIP_STAMPS, WIP_TASTES, inLayers, retoned, tonedTaste } from '../src/js/wip-tastes.js';

const source = readFileSync(new URL('../src/wip-page.js', import.meta.url), 'utf8');
const tastesSource = readFileSync(new URL('../src/js/wip-tastes.js', import.meta.url), 'utf8');
const section = (start, end) => source.slice(source.indexOf(start), source.indexOf(end));

function workerPage(createImageBitmap = async () => ({ close() {} })) {
  const workers = [];
  const timers = new Map();
  let timerId = 0;
  class Worker {
    listeners = {};
    messages = [];
    terminated = false;
    constructor() { workers.push(this); }
    addEventListener(type, handler) { this.listeners[type] = handler; }
    postMessage(message) { this.messages.push(message); }
    terminate() { this.terminated = true; }
    reply(extra = {}) {
      this.listeners.message({ data: { id: this.messages.at(-1).id, ...extra } });
    }
  }
  const code = section('/** Shrinks pictures in a worker', '/** `from` as a canvas').replace('import.meta.url', '"https://example.test/wip-page.js"');
  const ask = vm.runInNewContext(`${code}\nask`, {
    Worker, URL, createImageBitmap, console: { error() {} },
    setTimeout(fn, delay) { timers.set(++timerId, { fn, delay }); return timerId; },
    clearTimeout(id) { timers.delete(id); },
  });
  return { ask, workers, timers, expire: () => [...timers.values()][0].fn() };
}

test('a failed worker settles pending requests and rejects future work immediately', async () => {
  const page = workerPage();
  const pending = page.ask('outline', {});
  const queued = page.ask('shrink', {});
  await new Promise(setImmediate);
  const [worker] = page.workers;
  worker.listeners.error(new Error('startup failed'));
  assert.equal(await pending, null);
  assert.equal(await queued, null);
  assert.equal(await page.ask('outline', {}), null);
  assert.equal(worker.messages.length, 1);
  assert.equal(page.timers.size, 0);
  assert.equal(worker.terminated, true);
});

test('each worker request gets its own timeout after queued work reaches the front', async () => {
  let copies = 0;
  const page = workerPage(async () => { copies++; return { close() {} }; });
  const first = page.ask('outline', {});
  const second = page.ask('shrink', {});
  await new Promise(setImmediate);
  const [worker] = page.workers;
  assert.equal(worker.messages.length, 1);
  assert.equal(copies, 1);
  const [timer] = page.timers.keys();
  assert.equal(page.timers.size, 1);
  assert.ok(page.timers.get(timer).delay >= 25_000);
  worker.reply({ loops: [] });
  assert.deepEqual((await first).loops, []);
  await new Promise(setImmediate);
  assert.equal(worker.messages.length, 2);
  assert.equal(copies, 2);
  assert.equal(page.timers.has(timer), false);
  assert.equal(page.timers.size, 1);
  worker.reply({ data: 'second' });
  assert.equal((await second).data, 'second');
  assert.equal(page.timers.size, 0);
});

test('a timeout allows queued work to recover once, then a second timeout disables the worker', async () => {
  const page = workerPage();
  const pending = page.ask('shrink', {});
  const queued = page.ask('outline', {});
  await new Promise(setImmediate);
  page.expire();
  assert.equal(await pending, null);
  await new Promise(setImmediate);
  assert.equal(page.workers.length, 2);
  const [old, replacement] = page.workers;
  assert.equal(old.terminated, true);
  old.listeners.error(new Error('late error'));
  replacement.reply({ loops: [] });
  assert.deepEqual((await queued).loops, []);

  const unanswered = page.ask('shrink', {});
  const waiting = page.ask('outline', {});
  await new Promise(setImmediate);
  page.expire();
  assert.equal(await unanswered, null);
  assert.equal(await waiting, null);
  assert.equal(await page.ask('outline', {}), null);
  assert.equal(page.workers.length, 2);
  assert.equal(replacement.terminated, true);
  assert.equal(page.timers.size, 0);
});

test('a bitmap made after worker failure is closed without being sent', async () => {
  let finish;
  let closed = false;
  const page = workerPage(() => new Promise(resolve => { finish = resolve; }));
  const pending = page.ask('outline', {});
  const [worker] = page.workers;
  worker.listeners.error(new Error('startup failed'));
  const result = await Promise.race([pending, new Promise(resolve => setImmediate(resolve, 'pending'))]);
  finish({ close() { closed = true; } });
  await new Promise(setImmediate);
  assert.equal(result, null);
  assert.equal(closed, true);
  assert.equal(worker.messages.length, 0);
});

test('screen shrinking keeps one active job and only the latest pending size', async () => {
  const timers = new Map();
  const jobs = [];
  const image = {};
  let timerId = 0;
  const page = vm.runInNewContext(`${section('let ready = null;', 'function render()')}\n({ pictureFor, ready: () => ready })`, {
    image, render() {},
    shrunk(from, size) { return new Promise(resolve => jobs.push({ from, size, resolve })); },
    setTimeout(fn) { timers.set(++timerId, fn); return timerId; },
    clearTimeout(id) { timers.delete(id); },
  });
  const fire = () => { const [id, fn] = [...timers][0]; timers.delete(id); fn(); };
  page.pictureFor({ w: 100, h: 100 });
  fire();
  page.pictureFor({ w: 200, h: 200 });
  fire();
  page.pictureFor({ w: 300, h: 300 });
  fire();
  assert.equal(jobs.length, 1);
  jobs[0].resolve('old');
  await new Promise(setImmediate);
  assert.equal(page.ready(), null);
  assert.equal(jobs.length, 2);
  assert.equal(jobs[1].size.w, 300);
  jobs[1].resolve('latest');
  await new Promise(setImmediate);
  assert.equal(page.pictureFor({ w: 300, h: 300 }), 'latest');
  assert.equal(timers.size, 0);
  assert.equal(jobs.length, 2);
});

test('a saved outline keeps its taste, path and source width', () => {
  const path = {};
  const context = {
    outline: path, image: { width: 4000 }, taste: { line: { width: 0.003, color: '#E5383B' } }, color: '#FFD465', framePicture: () => 'frame',
  };
  vm.createContext(context);
  const look = vm.runInContext(`${section('/** What the taste adds', 'let ready = null;')}\nlook()`, context);
  context.taste = {};
  assert.equal(look.frame, 'frame');
  context.image = null;
  context.outline = null;
  let scale;
  let stroke;
  const ctx = { save() {}, restore() {}, translate() {}, scale(k) { scale = k; }, stroke(p) { stroke = p; } };
  look.behind(ctx, 0, 0, 1000, 1000);
  assert.equal(scale, 0.25);
  assert.equal(ctx.lineWidth, 12);
  assert.equal(ctx.strokeStyle, '#E5383B');
  assert.equal(stroke, path);
});

test('save reports failures from shrinking, encoding and downloading', async () => {
  for (const failure of ['shrink', 'encode', 'download']) {
    const messages = [];
    const save = vm.runInNewContext(`${section('async function save(', 'const SAVE_FORMATS')}\nsave`, {
      name: 'picture', image: {}, view: {}, shape: {}, parts: [], stamps: new Map(),
      PSD: 'image/vnd.adobe.photoshop',
      saving: false, loading: false, prepared: true, framePicture: () => ({}), tauri: null, updateSaveButtons() {},
      placed() {}, look() {}, asShown() {}, drawWithNoise: draw => draw(), savedLooks: new Set(), wipPicturePixels() { return {}; }, drawWip() {}, drawWipParts() {},
      async shrunk() { if (failure === 'shrink') throw new Error('shrink failed'); return {}; },
      document: { createElement(tag) {
        if (tag === 'a') return { click() { throw new Error('download failed'); } };
        return { getContext() {}, toBlob(done, type) { if (failure === 'encode') throw new Error('encoding failed'); done({ type }); } };
      } },
      URL: { createObjectURL() { return 'blob:test'; } },
      toast(message) { messages.push(message); }, console: { error() {} },
    });
    await save('image/png', [100, 100], 'png');
    assert.deepEqual(messages, ['画像を書き出せませんでした']);
  }
});

function loadingPage() {
  const buttons = Object.fromEntries(['empty', 'clear', 'add-text', 'add-stamp', 'reset', 'save'].map(id => [id, {}]));
  const copies = new Map();
  const outlines = new Map();
  const original = { name: 'A' };
  const context = vm.createContext({
    image: original, outline: null, name: 'A', CENTER: {}, views: new Map(),
    ready: null, readyTimer: 0, pictureRequest: null, pendingPicture: null,
    $: id => buttons[id], stage: { classList: { toggle() {} } },
    fitCanvas() {}, select() {}, letGo() {}, settle() {}, newPicture() {}, pictureName: null, clearTimeout() {}, showStamps() {}, setView() {},
    parts: [], selectedId: null, ACCOUNT_PART: 'account', accountName: '',
    framePicture: () => ({}),
    wipDay: () => '2026-12-20', withToday: p => p, readAccountName: async () => '@account', applyAccountName: () => [], keepParts() {},
    toast() {}, console: { error() {} },
    workCopy: file => new Promise((resolve, reject) => copies.set(file.name, { resolve, reject })),
    findOutline: picture => new Promise((resolve, reject) => outlines.set(picture.name, { resolve, reject })),
    showSaveMenu() {},
  });
  const page = vm.runInContext(`
    ${section('let prepared = false;', 'async function workCopy(file)')}
    ${section('async function load(file)', '/** Pointer position')}
    prepared = true;
    showPicture();
    ({ load, clearPicture })
  `, context);
  return {
    ...page, copies, outlines, original,
    image: () => context.image,
    saveDisabled: () => buttons.save.disabled,
    addDisabled: () => [buttons['add-text'].disabled, buttons['add-stamp'].disabled, buttons.reset.disabled],
  };
}

test('the save button waits for the working copy and its outline', async () => {
  const page = loadingPage();
  assert.deepEqual(page.saveDisabled(), false);
  const pending = page.load({ name: 'B' });
  assert.deepEqual(page.saveDisabled(), true);
  assert.deepEqual(page.addDisabled(), [false, false, false]);
  const next = { name: 'B' };
  page.copies.get('B').resolve(next);
  await new Promise(setImmediate);
  assert.deepEqual(page.saveDisabled(), true);
  page.outlines.get('B').resolve(null);
  await pending;
  assert.equal(page.image(), next);
  assert.deepEqual(page.saveDisabled(), false);
});

test('a superseded load keeps saving disabled until the latest load fails', async () => {
  const page = loadingPage();
  const first = page.load({ name: 'B' });
  let closed = false;
  page.copies.get('B').resolve({ name: 'B', close() { closed = true; } });
  await new Promise(setImmediate);
  const last = page.load({ name: 'C' });
  page.outlines.get('B').resolve(null);
  await first;
  assert.equal(closed, true);
  assert.deepEqual(page.saveDisabled(), true);
  page.copies.get('C').reject(new Error('could not open C'));
  await last;
  assert.equal(page.image(), page.original);
  assert.deepEqual(page.saveDisabled(), false);
});

test('clearing a pending picture and an outline exception leave saving usable on recovery', async () => {
  const page = loadingPage();
  const cleared = page.load({ name: 'B' });
  page.clearPicture();
  assert.deepEqual(page.saveDisabled(), true);
  const last = page.load({ name: 'C' });
  page.copies.get('C').resolve({ name: 'C' });
  await new Promise(setImmediate);
  page.outlines.get('C').resolve(null);
  await last;
  assert.deepEqual(page.saveDisabled(), false);
  page.copies.get('B').resolve({ name: 'B' });
  await cleared;
  assert.equal(page.image().name, 'C');
  const failed = page.load({ name: 'D' });
  let closed = false;
  page.copies.get('D').resolve({ name: 'D', close() { closed = true; } });
  await new Promise(setImmediate);
  page.outlines.get('D').reject(new Error('could not find outline'));
  await failed;
  assert.equal(closed, true);
  assert.equal(page.image().name, 'C');
  assert.deepEqual(page.saveDisabled(), false);
});

// A PNG header: only PNG and JPEG are taken (12-21).
function pngHeader(w, h) {
  const be32 = n => [(n >>> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255];
  return new Blob([Uint8Array.of(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13), 'IHDR', Uint8Array.of(...be32(w), ...be32(h))]);
}

function workCopyFor({ width, height, bitmap } = {}) {
  const seen = { drawn: null, revoked: false, bitmapCalls: 0, images: 0 };
  class Image {
    naturalWidth = width;
    naturalHeight = height;
    constructor() { seen.images++; }
    set src(value) { queueMicrotask(() => this.onload()); }
  }
  const ctx = { drawImage(...args) { seen.drawn = args; } };
  const canvas = { getContext() { return ctx; } };
  const workCopy = vm.runInNewContext(`${section('/** The picture in `file` as an img element', 'async function load(file)')}\nworkCopy`, {
    IMAGE_UNREADABLE, checkedImageSize, workSize, Image, queueMicrotask,
    async createImageBitmap(file, options) { seen.bitmapCalls++; return bitmap(options); },
    document: { createElement() { return canvas; } },
    URL: { createObjectURL() { return 'blob:test'; }, revokeObjectURL() { seen.revoked = true; } },
    console: { error() {} },
  });
  return { workCopy, seen, canvas, Image };
}

test('workCopy falls back to the loaded image when bitmap creation fails', async () => {
  for (const [width, height] of [[100, 75], [4000, 3000]]) {
    const { workCopy, seen, canvas, Image } = workCopyFor({
      width, height, bitmap() { throw new Error('unsupported bitmap creation'); },
    });
    assert.equal(await workCopy(pngHeader(width, height)), canvas);
    const { w, h } = workSize(width, height);
    assert.equal(canvas.width, w);
    assert.equal(canvas.height, h);
    assert.ok(seen.drawn[0] instanceof Image);
    assert.deepEqual(seen.drawn.slice(1), [0, 0, w, h]);
    assert.equal(seen.bitmapCalls, 1);
    assert.equal(seen.images, 1);
    assert.equal(seen.revoked, true);
  }
});

test('workCopy shrinks a picture whose header was read without loading it as an img', async () => {
  const { workCopy, seen } = workCopyFor({
    bitmap: ({ resizeWidth, resizeHeight }) => ({ width: resizeWidth, height: resizeHeight }),
  });
  assert.deepEqual(await workCopy(pngHeader(4000, 3000)), { width: 2000, height: 1500 });
  assert.equal(seen.images, 0);
});

test('workCopy refuses an unchecked format before loading it', async () => {
  const { workCopy, seen } = workCopyFor();
  await assert.rejects(workCopy(new Blob(['unknown'])), { message: IMAGE_UNREADABLE });
  assert.equal(seen.images, 0);
  assert.equal(seen.bitmapCalls, 0);
  assert.equal(seen.revoked, false);
});

test('workCopy refuses either oversized side before decoding', async () => {
  for (const [width, height] of [[5001, 1], [1, 5001]]) {
    const { workCopy, seen } = workCopyFor();
    await assert.rejects(workCopy(pngHeader(width, height)), { message: IMAGE_TOO_LARGE });
    assert.equal(seen.images, 0);
    assert.equal(seen.bitmapCalls, 0);
  }
});

test('reset tolerates unavailable localStorage', () => {
  const storedParts = vm.runInNewContext(`${section('function storedParts()', 'function addText()')}\nstoredParts`, {
    trialParams: new URLSearchParams('?reset'), STORE: 'wip-parts',
    localStorage: { removeItem() { throw new Error('storage denied'); } },
    console: { error() {} },
  });
  assert.equal(storedParts(), null);
});

test('pagehide saves only after the initial parts exist, including deliberately empty stored parts', async () => {
  for (const stored of [null, []]) {
    const writes = [];
    const listeners = {};
    let finishFonts;
    let fail = true;
    const page = vm.runInNewContext(`
      let parts = [], prepared = false, accountName = '';
      const readAccountName = async () => '', applyAccountName = () => parts;
      const taste = {}, shape = {}, STORE = 'wip-parts';
      ${section('let keepTimer = 0;', 'function changePart(')}
      async () => {
        ${section('const today = wipDay(', '/** The map of where')}
        await fonts;
        ${section('if (!stored) parts = firstParts(today);', 'prepared = true;')}
      }
    `, {
      wipDay: () => '2026-12-18', storedParts: () => stored, image: null, ofTaste: key => key, retoned: p => p, textColor: () => '',
      ACCOUNT_PART: 'account', accountStyle: undefined,
      firstParts: day => {
        if (fail) throw new Error('could not make initial parts');
        return [day];
      },
      setTaste() {}, setShape() {}, clearTimeout() {},
      fonts: new Promise(resolve => { finishFonts = resolve; }),
      window: { addEventListener(type, handler) { listeners[type] = handler; } },
      $: () => ({ addEventListener() {} }),
      localStorage: { setItem(key, value) { writes.push(JSON.parse(value)); } },
    });
    const initial = page();
    listeners.pagehide();
    if (stored === null) assert.deepEqual(writes, []);
    finishFonts();
    if (stored === null) {
      await assert.rejects(initial, /could not make initial parts/);
      listeners.pagehide();
      assert.deepEqual(writes, []);
      fail = false;
      await page();
    } else {
      await initial;
    }
    listeners.pagehide();
    assert.deepEqual(writes.at(-1), stored ?? ['2026-12-18']);
  }
});

test('an OS close request commits text and saves parts before closing', async () => {
  const listeners = {};
  const calls = [];
  vm.runInNewContext(section('let closeSaveFailed', 'function changePart('), {
    saving: false, image: null,
    window: { addEventListener(type, handler) { listeners[type] = handler; } },
    $: () => ({ addEventListener() {} }),
    stopEditing(keep) { calls.push(keep); },
    keepNow() { calls.push('save'); return true; },
    tauri: { core: { invoke(command) { calls.push(command); } } },
  });
  await listeners['wip-close-requested']({ preventDefault() { calls.push('handled'); } });
  assert.deepEqual(calls, ['handled', 'keep_wip_open', true, 'save', 'close_wip']);
});

test('closing retries the save but permits native destruction after a second failure', async () => {
  const calls = [];
  const button = { disabled: false };
  let finishClose;
  const close = vm.runInNewContext(`${section('let closeSaveFailed', "$('close').addEventListener")}
closeWip`, {
    saving: false, image: null,
    $: () => button,
    stopEditing(keep) { calls.push(keep); },
    keepNow() { calls.push('save'); return false; },
    toast(message) { calls.push(message); },
    tauri: { core: { invoke(command) {
      calls.push(command);
      return new Promise(resolve => { finishClose = resolve; });
    } } },
  });
  await close();
  assert.deepEqual(calls, [true, 'save', 'Error: WIPの編集を保存できませんでした']);
  assert.equal(button.disabled, false);
  calls.length = 0;
  const pending = close();
  assert.deepEqual(calls, [true, 'save', 'close_wip']);
  await close();
  assert.deepEqual(calls, [true, 'save', 'close_wip']);
  finishClose();
  await pending;
  assert.equal(button.disabled, false);
});

test('a picture that was not saved is asked about before closing', async () => {
  const calls = [];
  const nodes = {};
  const $ = id => nodes[id] ??= { hidden: true, focus() {}, addEventListener() {} };
  const { close, lose } = vm.runInNewContext(`${section('let closeSaveFailed', "$('close').addEventListener")}
({ close: closeWip, lose: on => { unsavedPicture = on; } })`, {
    saving: false, image: null, $, stopEditing() {}, keepNow: () => true, toast() {},
    tauri: { core: { invoke(command) { calls.push(command); } } },
  });
  lose(true);
  for (const leave of [() => nodes['confirm-cancel'].onclick(), () => nodes['confirm-modal'].onkeydown({ key: 'Escape' })]) {
    const pending = close();
    assert.equal(nodes['confirm-modal'].hidden, false);
    assert.equal(nodes.modal.inert, true);
    leave();
    await pending;
    assert.deepEqual(calls, []);
    assert.equal(nodes['confirm-modal'].hidden, true);
    assert.equal(nodes.modal.inert, false);
  }
  const pending = close();
  nodes['confirm-ok'].onclick();
  await pending;
  assert.deepEqual(calls, ['close_wip']);
  lose(false);
  await close();
  assert.deepEqual(calls, ['close_wip', 'close_wip']);
});

test('a saved picture that was changed since is asked about, until it looks as it was saved', () => {
  const page = vm.runInNewContext(`${section('let unsavedPicture = false;', 'const CLOSE')}
({ isUnsaved, saved: () => { unsavedPicture = false; savedLooks.add(asShown()); }, set: change => { ({ view, shape, taste, parts } = { view, shape, taste, parts, ...change }); } })`, {
    image: {}, view: { x: 0, y: 0, zoom: 1, angle: 0 }, shape: { id: 'square' }, taste: { id: 'none' }, toneIds: {},
    parts: [{ id: 'a', text: 'A', spots: { square: { x: 0.1 }, tall: { x: 0.2 } } }],
  });
  const before = { view: { x: 0, y: 0, zoom: 1, angle: 0 }, shape: { id: 'square' }, taste: { id: 'none' }, parts: [{ id: 'a', text: 'A', spots: { square: { x: 0.1 }, tall: { x: 0.3 } } }] };
  assert.equal(page.isUnsaved(), true);
  page.saved();
  assert.equal(page.isUnsaved(), false);
  for (const change of [
    { view: { ...before.view, x: 0.2 } }, { shape: { id: 'tall' } }, { taste: { id: 'other' } },
    { parts: [] }, { parts: [{ ...before.parts[0], text: 'B' }] },
  ]) {
    page.set(change);
    assert.equal(page.isUnsaved(), true, JSON.stringify(change));
    page.set(before);
    assert.equal(page.isUnsaved(), false);
  }
});

test('quitting asks about a picture that was not saved, and goes on after the answer', async () => {
  const calls = [];
  const nodes = { 'confirm-modal': { hidden: true } };
  const listeners = {};
  const $ = id => nodes[id] ??= { hidden: true, focus() {}, addEventListener() {} };
  const lose = vm.runInNewContext(`${section('const SAVING_NOW', "$('close').addEventListener")}
on => { unsavedPicture = on; }`, {
    saving: false, image: null, $, stopEditing() {}, keepNow: () => true, toast() {},
    window: { addEventListener(type, handler) { listeners[type] = handler; } },
    tauri: { core: { invoke(command) { calls.push(command); } } },
  });
  const quit = update => {
    let goes = true;
    listeners['wip-before-quit']({ detail: { update }, preventDefault() { goes = false; } });
    return goes;
  };
  assert.equal(quit(false), true);
  lose(true);
  assert.equal(quit(false), false);
  assert.match(nodes['confirm-message'].textContent, /終了/);
  assert.equal(quit(false), false, 'asked again while the question is there');
  nodes['confirm-cancel'].onclick();
  await new Promise(setImmediate);
  assert.deepEqual(calls, []);
  assert.equal(quit(true), false);
  assert.match(nodes['confirm-message'].textContent, /閉じ/);
  nodes['confirm-cancel'].onclick();
  await new Promise(setImmediate);
  assert.equal(quit(false), false);
  nodes['confirm-ok'].onclick();
  await new Promise(setImmediate);
  assert.deepEqual(calls, ['quit_from_wip']);
  assert.equal(quit(false), true);
});

test('the window stays, and the app too, while a picture is being saved', async () => {
  const listeners = {};
  const calls = [];
  const close = vm.runInNewContext(`${section("const SAVING_NOW", "$('close').addEventListener")}
closeWip`, {
    saving: true,
    window: { addEventListener(type, handler) { listeners[type] = handler; } },
    $: () => ({ disabled: false }),
    stopEditing() { calls.push('edit'); }, keepNow() { calls.push('keep'); return true; },
    toast(message) { calls.push(message); },
    tauri: { core: { invoke(command) { calls.push(command); } } },
  });
  await close();
  listeners['wip-before-quit']({ preventDefault() { calls.push('stay'); } });
  assert.deepEqual(calls, ['書き出しが終わってから閉じてください', 'stay', '書き出しが終わってから閉じてください']);
});

test('a non-image fails without replacing the current picture', async () => {
  const page = loadingPage();
  const attempt = page.load({ name: 'notes.txt' });
  page.copies.get('notes.txt').reject(new Error('unreadable image'));
  await attempt;
  assert.equal(page.image(), page.original);
  assert.equal(page.outlines.size, 0);
  assert.deepEqual(page.saveDisabled(), false);
});

test('file selection and a file drop both forward the selected file to load', () => {
  const buttons = {};
  const listeners = {};
  const loaded = [];
  const classes = new Set();
  vm.runInNewContext(section("$('clear').addEventListener", 'async function save('), {
    $: id => buttons[id] ??= { addEventListener(type, handler) { this[type] = handler; } },
    clearPicture() {},
    load: file => loaded.push(file),
    window: { addEventListener(type, handler) { listeners[type] = handler; } },
    stage: { classList: { add: value => classes.add(value), remove: value => classes.delete(value) } },
  });
  const file = { name: 'example.png' };
  const selection = { files: [file], value: 'example.png' };
  buttons.file.change({ target: selection });
  assert.equal(selection.value, '');
  let prevented = 0;
  const event = { dataTransfer: { types: ['Files'], files: [file] }, preventDefault() { prevented++; } };
  listeners.dragover(event);
  assert.equal(classes.has('is-over'), true);
  listeners.drop(event);
  assert.equal(classes.has('is-over'), false);
  assert.deepEqual(loaded, [file, file]);
  assert.equal(prevented, 2);
});

test('part IDs work when the WebView lacks randomUUID', () => {
  const makeId = vm.runInNewContext(`${section('function newPartId()', '/** A new text')}
newPartId`, {
    crypto: { getRandomValues(words) { words.set([123, 456, 789, 321]); return words; } },
  });
  assert.equal(makeId(), '123-456-789-321');
});

test('each picture uses the configured account name and retains only the previous appearance', () => {
  const account = { id: 'account', text: 'edited', font: 'Abel', color: '#FFFFFF', spots: { square: { x: 1, y: 2, size: 3, angle: 4 } } };
  const date = { id: 'date', text: 'today' };
  const stamp = { id: 'stamp', stamp: 'star' };
  const reset = vm.runInNewContext(`${section('function applyAccountName(', 'function storedParts()')}
applyAccountName`, {
    accountStyle: account, parts: [account, date, stamp], ACCOUNT_PART: 'account', ACCOUNT_SAMPLE: '@account', accountHidden: false, pictureName: null, inLayers,
  });
  // No name is set: the sample stands in for it.
  const blank = reset('  ');
  assert.deepEqual(blank.map(p => [p.id, p.text, p.sample]), [['stamp', undefined, undefined], ['account', '@account', true], ['date', 'today', undefined]]);
  const next = reset('  @日本語  ');
  // The stamp lies under the texts, though it was added last.
  assert.deepEqual(next.map(p => p.id), ['stamp', 'account', 'date']);
  assert.deepEqual({ ...next[1] }, { ...account, text: '@日本語', sample: undefined });
  assert.deepEqual([next[0], next[2]], [stamp, date]);
  // Taken away by hand: it stays away whatever the name is.
  const hidden = vm.runInNewContext(`${section('function applyAccountName(', 'function storedParts()')}
applyAccountName`, {
    accountStyle: account, parts: [account, date, stamp], ACCOUNT_PART: 'account', ACCOUNT_SAMPLE: '@account', accountHidden: true, pictureName: null, inLayers,
  });
  assert.deepEqual(Array.from(hidden('@日本語')), [stamp, date]);
});

test('a name typed over the sample is kept, and the parts still count as laid out', async () => {
  const run = async (typed, sent = []) => {
    const context = {
      parts: [{ id: 'account', text: typed, sample: true }], ACCOUNT_PART: 'account', ACCOUNT_SAMPLE: '@account', TOUCHED: 'touched', ofTaste: key => key,
      arranged: false, arrangedBefore: true, accountName: '', rebase() {}, keepParts() {}, toast() {}, console,
      localStorage: { removeItem: key => sent.push(key) },
      tauri: { core: { invoke: async (command, args) => { sent.push([command, args.name]); return args.name; } } },
    };
    await vm.runInNewContext(`${section('function untouch()', 'async function readAccountName()')}
      ${section('async function nameAccount(', 'function hideAccount(')}
      nameAccount(parts[0].text)`, context);
    return { sent, context };
  };
  const named = await run('@me');
  assert.deepEqual(named.sent, ['touched', ['name_wip_account', '@me']]);
  assert.deepEqual([named.context.accountName, named.context.arranged, named.context.parts[0].sample], ['@me', true, undefined]);
  const same = await run('@account');
  assert.deepEqual([same.sent, same.context.parts[0].sample], [['touched'], true]);
});

test('the sample name is not in the file that is written', async () => {
  const drawn = [];
  const messages = [];
  const blob = { type: 'image/png', arrayBuffer: async () => new ArrayBuffer(1) };
  const run = async parts => vm.runInNewContext(`${section('async function save(', 'const SAVE_FORMATS')}
save('image/png', [1, 1], 'png')`, {
    PSD: 'psd', ACCOUNT_SAMPLE: '@account', saving: false, loading: false, prepared: true, framePicture: () => ({}), updateSaveButtons() {},
    name: 'a', image: {}, view: {}, shape: {}, parts, stamps: new Map(),
    tauri: { core: { convertFileSrc: () => 'wip-save://localhost/save' } },
    URL, placed() {}, look() {}, asShown() {}, drawWithNoise: draw => draw(), savedLooks: new Set(), wipPicturePixels() {}, drawWip() {},
    drawWipParts: (ctx, w, h, list) => drawn.push(list.map(p => p.id)),
    shrunk: async () => ({}), document: { createElement: () => ({ getContext() {}, toBlob: done => done(blob) }) },
    fetch: async () => ({ ok: true, status: 204 }), toast: m => messages.push(m), console: { error() {} },
  });
  await run([{ id: 'account', sample: true }, { id: 'day' }]);
  await run([{ id: 'account' }, { id: 'day' }]);
  assert.deepEqual(drawn.map(l => Array.from(l)), [['day'], ['account', 'day']]);
  assert.deepEqual(messages, ['見本の@accountは入れていません']);
});

test('native save sends one compressed image and cancellation is silent', async () => {
  const calls = [];
  const messages = [];
  const bytes = new Uint8Array([137, 80, 78, 71]).buffer;
  const blob = { type: 'image/png', arrayBuffer: async () => bytes };
  let finish;
  const save = vm.runInNewContext(`${section('async function save(', 'const SAVE_FORMATS')}
save`, {
    PSD: 'image/vnd.adobe.photoshop', saving: false, loading: false, prepared: true, framePicture: () => ({}), updateSaveButtons() {},
    name: '日本語 #', image: {}, view: {}, shape: {}, parts: [], stamps: new Map(),
    tauri: { core: { convertFileSrc: () => 'wip-save://localhost/save' } },
    URL, placed() {}, look() {}, asShown() {}, drawWithNoise: draw => draw(), savedLooks: new Set(), wipPicturePixels() {}, drawWip() {}, drawWipParts() {},
    async shrunk() { return {}; },
    document: { createElement(tag) {
      assert.equal(tag, 'canvas');
      return { getContext() {}, toBlob(done) { done(blob); } };
    } },
    fetch(url, options) {
      calls.push({ url: new URL(url), options });
      return new Promise(resolve => { finish = resolve; });
    },
    toast(message) { messages.push(message); }, console: { error() {} },
  });
  const pending = save('image/png', [100, 100], 'png');
  await save('image/png', [100, 100], 'png');
  await new Promise(setImmediate);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url.searchParams.get('name'), '日本語 #_wip.png');
  assert.equal(calls[0].options.body, bytes);
  assert.equal(calls[0].options.headers['Content-Type'], 'image/png');
  finish({ ok: true, status: 204 });
  await pending;
  assert.deepEqual(messages, []);
  const retry = save('image/png', [100, 100], 'png');
  await new Promise(setImmediate);
  finish({ ok: false, text: async () => '保存先への書き込みに失敗しました' });
  await retry;
  assert.deepEqual(messages, ['画像を書き出せませんでした: 保存先への書き込みに失敗しました']);
});

test('removing the account keeps its appearance in storage without its text', () => {
  const stored = [];
  const account = { id: 'account', text: 'temporary edit', font: 'Abel', color: '#FFFFFF', spots: {} };
  vm.runInNewContext(`${section('let keepTimer = 0;', 'let closeSaveFailed')}
    partsRead = true;
    keepParts();
    parts = [];
    keepNow();
  `, {
    parts: [account], accountStyle: undefined, ACCOUNT_PART: 'account', ofTaste: key => key, STORE: 'wip-parts-v1',
    clearTimeout() {}, setTimeout() {},
    window: { addEventListener() {} },
    localStorage: { setItem(key, value) { stored.push(JSON.parse(value)); } },
  });
  assert.deepEqual(stored, [[{ ...account, text: '' }]]);
});

test('a frame is read once, and the image can be saved only when it is there', async () => {
  const reads = [];
  const messages = [];
  const states = [];
  let fail = true;
  const context = vm.createContext({
    taste: { frames: { square: 'a.png', tall: 'b.png' } }, shape: { id: 'square' }, frames: new Map(), framesAsked: new Set(),
    Image: class { async decode() { reads.push(this.src); if (fail) throw new Error('no file'); } },
    render() {}, updateSaveButtons() { states.push(page.framePicture() !== null); },
    toast(message) { messages.push(message); }, console: { error() {} },
  });
  const page = vm.runInContext(`${section('/** The picture of the frame', '/** What the taste adds')}\n({ framePicture, loadFrame })`, context);
  await page.loadFrame();
  assert.equal(page.framePicture(), null);
  assert.equal(messages.length, 1);
  fail = false;
  await Promise.all([page.loadFrame(), page.loadFrame()]);
  await page.loadFrame();
  assert.deepEqual(reads, ['a.png', 'a.png']);
  assert.deepEqual(states, [false, true]);
  context.shape = { id: 'tall' };
  assert.equal(page.framePicture(), null);
});

test('the texts lie over the stamps, and each kind keeps its order', () => {
  const ids = list => inLayers(list).map(p => p.id).join(' ');
  assert.equal(ids([{ id: 't1', text: 'a' }, { id: 's1', stamp: 'x' }, { id: 't2', text: '' }, { id: 's2', stamp: 'x' }]), 's1 s2 t1 t2');
  assert.match(source, /parts = inLayers\(\[\.\.\.parts, part\]\);/);
});

test('the stamps lie in their layers whichever was added first, and each named one is there', () => {
  const list = ['simple-check', 'simple-wip', 'simple-man', 'simple-ok', 'simple-label', 'simple-arrow'].map(stamp => ({ stamp }));
  assert.deepEqual(inLayers(list).map(p => p.stamp), ['simple-man', 'simple-label', 'simple-wip', 'simple-check', 'simple-ok', 'simple-arrow']);
  const known = new Set(WIP_STAMPS.map(s => s.id));
  const named = tastesSource.split('const UNDER')[1].split('const layer')[0].match(/'[^']+'/g).map(s => s.slice(1, -1));
  assert.equal(new Set(named).size, named.length);
  for (const id of named) assert.ok(known.has(id), id);
});

test('parts nobody changed are laid out anew, and changed ones are read back', () => {
  const read = touched => {
    const store = { 'wip-parts-v2-cool': '["another"]', 'wip-parts-touched-cool': '1', 'wip-parts-v2-simple': '[1]', ...(touched && { 'wip-parts-touched-simple': '1' }) };
    return vm.runInNewContext(`let arranged = true; ${section('function storedParts()', 'function addText()')}; [storedParts(), arranged]`, {
      trialParams: new Map(), STORE: 'wip-parts-v2', TOUCHED: 'wip-parts-touched', SEEN_IN: 'wip-parts-shape', WIP_SHAPES, shape: WIP_SHAPES[0], partsShape: null, WIP_STAMPS: [], usableParts: list => list, ofTaste: key => `${key}-simple`,
      localStorage: { getItem: key => store[key] ?? null }, console,
    });
  };
  assert.deepEqual(JSON.stringify(read(false)), '[null,true]');
  assert.deepEqual(JSON.stringify(read(true)), '[[1],false]');
});

test('each taste keeps the parts changed on it, and they follow a shape changed meanwhile', () => {
  const store = {};
  const touched = new Set();
  const context = {
    ACCOUNT_PART: 'account', accountName: '', calls: [], settle() {}, rebase() {}, trialParams: new Map(),
    setTaste(next) { this.taste = next; }, letGo() {}, render() {}, keepParts() {}, boxOf: () => ({}), console,
    wipDay: () => 'today', withToday: p => p, retoned: p => p, textColor: () => '', applyAccountName() { return this.parts; },
    carrySpot: (from, to, spot) => `${spot} ${from.id}>${to.id}`,
  };
  const state = vm.runInNewContext(`let taste = { id: 'cool' }, shape = { id: 'square' }, arranged = false, prepared = true, partsRead = true, stored = null, accountStyle, partsShape = shape;
    let parts = [{ id: 'account', spots: { square: 'low' } }, { id: 'bolt', spots: { square: 'here' } }];
    const setTaste = next => { taste = next; }, applyAccountName = () => [accountStyle, ...parts].filter(Boolean);
    const keepNow = () => { store[taste.id] = parts; seenIn[taste.id] = partsShape; if (!arranged) touched.add(taste.id); };
    const storedParts = () => { if (!touched.has(taste.id)) return null; arranged = false; partsShape = seenIn[taste.id]; return store[taste.id]; };
    const arrange = () => { parts = [{ id: 'laid out' }]; };
    ${section('/** Takes the parts along', '/** So does the picture')}
    ${section('function openTaste(', '/** Changes the frame and the stamps')}
    ${section('function readParts()', 'setTaste(taste);')}
    ({ open: id => openTaste({ id }), shape: id => { followShape({ id }); shape = { id }; }, seen: () => JSON.stringify([taste.id, arranged, parts]) })`, { ...context, setTaste: undefined, applyAccountName: undefined, store, touched, seenIn: {} });
  state.open('simple');
  assert.equal(state.seen(), JSON.stringify(['simple', true, [{ id: 'laid out' }]]));
  state.shape('tall');
  state.open('cool');
  assert.equal(state.seen(), JSON.stringify(['cool', false, [{ id: 'account', spots: { square: 'low', tall: 'low square>tall' } }, { id: 'bolt', spots: { square: 'here', tall: 'here square>tall' } }]]));
});

test('texts get the color of the frame, but for one chosen by hand, even when it is that of a tone', () => {
  const [simple, cute, cool] = ['simple', 'cute', 'cool'].map(id => WIP_TASTES.find(t => t.id === id));
  const context = {
    image: null,
    taste: tonedTaste(cute, 'black'), toneIds: { cute: 'red' }, prepared: true, accountStyle: { color: '#000000' }, retoned, tonedTaste,
    parts: [{ id: 'a', color: '#000000' }, { id: 'b', color: '#000000', ownColor: true }, { id: 'c', color: '#E5DDDD', light: true }], keepParts() {}, showTones() {}, loadFrame() {}, updateSaveButtons() {}, render() {},
    $: () => ({ children: [] }), simple, cute, cool,
  };
  const seen = vm.runInNewContext(`${section("const TEXT_COLOR = ", 'const STORE = ')}
    ${section('function setTaste(', "$('frames').append(")}
    const seen = [textColor()];
    for (const next of [cute, simple, cool]) { setTaste(next); seen.push(textColor(), [...parts, accountStyle].map(p => p.color)); }
    JSON.stringify(seen)`, context);
  assert.deepEqual(JSON.parse(seen), [
    '#000000',
    '#E8001E', ['#E8001E', '#000000', '#E8001E', '#E8001E'],
    '#000000', ['#000000', '#000000', '#E5DDDD', '#000000'],
    '#9B00FF', ['#9B00FF', '#000000', '#B4FFAC', '#9B00FF'],
  ]);
});

test('pressing a tone keeps the taste, and pressing the chosen one does nothing', () => {
  const cute = WIP_TASTES.find(t => t.id === 'cute');
  const run = (taste, next) => {
    const done = [];
    const id = vm.runInNewContext(`${section('function setTone(', 'const measure = document')} setTone(next); JSON.stringify(toneIds)`, {
      taste, next, WIP_TASTES, toneIds: { simple: 'blue', cute: 'lavender' }, TONES: 'wip-tones', localStorage: { setItem() {} }, console,
      letGo() {}, settle() {}, rebase() {}, toneStamps() {}, setTaste: t => done.push(t.id),
    });
    return [JSON.parse(id), ...done];
  };
  const red = cute.tones.find(t => t.id === 'red');
  assert.deepEqual(run(tonedTaste(cute, 'black'), red), [{ simple: 'blue', cute: 'red' }, 'cute']);
  assert.deepEqual(run(tonedTaste(cute, 'red'), red), [{ simple: 'blue', cute: 'lavender' }]);
});

test('without a picture, only what the taste put under its button waits, unless it is chosen', () => {
  const at = (id, x, extra) => ({ id, spots: { square: { x, y: 0, size: 0.1, angle: 0 } }, ...extra });
  const seen = (image, selectedId) => [...vm.runInNewContext(`${section('/** Whether a part would lie under the button', 'let toastTimer = 0;')}
    visibleParts().map(p => p.id)`, {
    image, selectedId, spotBounds, boxOf: () => ({ w: 1, h: 1 }), cssPixel: () => 1 / 760, shape: { id: 'square' }, ACCOUNT_PART: 'account', BUTTON_HALF: 76,
    taste: { layout: [{ stamp: 'bow', x: 0.1 }] }, layoutPlace: p => () => ({ x: p.x, y: 0 }),
    parts: [at('side', 0.3), at('middle', 0.1, { stamp: 'bow' }), at('moved', 0.05, { stamp: 'bow' }), at('text', 0.1), at('day', 0, { day: '2026.12.23' }), at('account', 0)],
  })];
  assert.deepEqual(seen(null, null), ['side', 'moved', 'text', 'day', 'account']);
  assert.deepEqual(seen(null, 'middle'), ['side', 'middle', 'moved', 'text', 'day', 'account']);
  assert.equal(seen({}, null).length, 6);
});

test('a part added without a picture lies above its button in every shape, and in the middle with one', () => {
  const part = { id: 'a', spots: { square: { x: 0, y: 0, size: 0.2, angle: 0 }, wide: { x: 0, y: 0, size: 0.2, angle: 0 } } };
  const add = image => vm.runInNewContext(`${section('/** A new part in the middle', 'let toastTimer = 0;')} clearOfButton(part)`, {
    image, part, spotBounds, boxOf: () => ({ w: 1, h: 1 }), cssPixel: () => 1 / 640, BUTTON_HALF: 76, WIP_SHAPES: [{ id: 'square', h: 1 }, { id: 'wide', h: 1 }],
  });
  for (const { y } of Object.values(add(null).spots)) assert.ok(y + 0.1 < -76 / 640);
  assert.equal(add({}).spots.square.y, 0);
});

test('texts and stamps can be added before there is a picture', () => {
  const page = loadingPage();
  page.clearPicture();
  assert.deepEqual(page.addDisabled(), [false, false, false]);
});

test('of the stored tones only those that a taste has are used', async () => {
  const { usableTones } = await import('../src/js/wip-tastes.js');
  assert.deepEqual(usableTones({ simple: 'label', cute: 'constructor', cool: 'pink', other: 'black' }), { cool: 'pink' });
  for (const bad of [null, 3, 'x', []]) assert.deepEqual(usableTones(bad), {});
});

test('the parts follow from the shape they were left in, not from the one the window opens with', () => {
  const run = (from, to) => {
    const context = { partsShape: { id: from }, prepared: true, arranged: false, trialParams: new Map(), boxOf: () => ({}), keepParts() {},
      parts: [{ id: 'bolt', spots: { square: 'square', tall: 'tall' } }], carrySpot: (a, b, spot) => `${spot} ${a.id}>${b.id}` };
    vm.runInNewContext(`${section('/** Takes the parts along', '/** So does the picture')} followShape({ id: '${to}' })`, context);
    return [context.partsShape.id, { ...context.parts[0].spots }];
  };
  assert.deepEqual(run('tall', 'square'), ['square', { square: 'tall tall>square', tall: 'tall' }]);
  assert.deepEqual(run('tall', 'tall'), ['tall', { square: 'square', tall: 'tall' }]);
});

test('a name given up with Escape is not kept, and one changed for the picture is', () => {
  const run = (keep, sample) => {
    const named = [];
    const context = { editing: true, arrangedBefore: true, ACCOUNT_PART: 'account', pictureName: null, before: { id: 'account', text: '@old', sample, spots: {} },
      part: { id: 'account', text: '@new', sample }, $: () => ({}), changePart(id, change) { Object.assign(context.part, change); }, untouch() { named.push('untouch'); },
      nameAccount: text => named.push(text), removePart() {}, settle() {}, render() {} };
    context.selected = () => context.part;
    vm.runInNewContext(`${section('function stopEditing(', '// The Japanese input can send')} stopEditing(${keep})`, context);
    return [named, context.pictureName, context.part.text];
  };
  assert.deepEqual(run(false, true), [['untouch'], null, '@old']);
  assert.deepEqual(run(true, true), [['@new'], null, '@new']);
  assert.deepEqual(run(true, undefined), [[], '@new', '@new']);
  assert.deepEqual(run(false, undefined), [['untouch'], null, '@old']);
});
