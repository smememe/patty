// node --test tests/menu-action.test.mjs
import { readVolume, soundPlayer } from '../src/js/sounds.js';
import { describe, test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import {
  COMMON_MENU_MESSAGE,
  WINDOWS_MENU_MESSAGE,
  endFreshSteps,
  markPasted,
  actionBody,
  actionText,
  applyActionUpdate,
  availableActionTypes,
  availableStepTypes,
  blankAction,
  cancelCountdown,
  createBindingSaveQueue,
  isBindingEmpty,
  isComplete,
  isMenuAllowed,
  normalizeAppId,
  typeChips,
  spotifyTarget,
  urlHostName,
  validateUrl, fromHome } from '../src/js/actions-ui.js';

class FakeEl {
  constructor(tag) {
    this.tag = tag;
    this.className = '';
    this.attrs = new Map();
    this.children = [];
    this.textContent = '';
    this.innerHTML = '';
    this.hidden = false;
    this.disabled = false;
    this.value = '';
    this.type = '';
    this.title = '';
    this.selected = false;
    this.listeners = new Map();
    this.classList = {
      add: cls => this.classList.toggle(cls, true),
      remove: cls => this.classList.toggle(cls, false),
      toggle: (cls, force) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        if (force) set.add(cls);
        else set.delete(cls);
        this.className = [...set].join(' ');
      },
    };
  }
  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  removeAttribute(k) { this.attrs.delete(k); }
  getAttribute(k) { return this.attrs.get(k) ?? null; }
  append(...nodes) { this.children.push(...nodes); }
  prepend(...nodes) { this.children.unshift(...nodes); }
  replaceChildren(...nodes) { this.children = [...nodes]; }
  addEventListener(ev, fn) { this.listeners.set(ev, fn); }
  querySelector(sel) {
    const cls = sel.startsWith('.') ? sel.slice(1) : null;
    const found = walk(this, e => (cls ? hasClass(e, cls) : e.tag === sel))[0];
    if (found) return found;
    if (sel === 'input' && this.innerHTML.includes('<input')) return new FakeEl('input');
    return null;
  }
}

function walk(root, pred, out = []) {
  if (pred(root)) out.push(root);
  for (const ch of root.children ?? []) walk(ch, pred, out);
  return out;
}

function hasClass(el, name) {
  return (el.className ?? '').split(/\s+/).includes(name);
}

describe('menu action profile restrictions', () => {
  let hadDocument = false;
  let prevDocument;

  before(() => {
    hadDocument = Object.hasOwn(globalThis, 'document');
    prevDocument = globalThis.document;
    globalThis.document = {
      body: new FakeEl('body'),
      createElement: tag => new FakeEl(tag),
    };
  });

  after(() => {
    if (hadDocument) globalThis.document = prevDocument;
    else delete globalThis.document;
  });

  test('action and macro step type lists hide menu in the common profile and show it in app profiles', () => {
    const commonActions = availableActionTypes({ allowMenu: false }).map(t => t.id);
    const appActions = availableActionTypes({ allowMenu: true }).map(t => t.id);
    assert.ok(!commonActions.includes('menu'));
    assert.ok(appActions.includes('menu'));

    const commonSteps = availableStepTypes({ allowMenu: false }).map(t => t.id);
    const appSteps = availableStepTypes({ allowMenu: true }).map(t => t.id);
    assert.ok(!commonSteps.includes('menu'));
    assert.ok(appSteps.includes('menu'));

    const commonChips = typeChips(null, () => {}, null, { allowMenu: false });
    const appChips = typeChips(null, () => {}, null, { allowMenu: true });
    assert.ok(!walk(commonChips, e => e.className === 'type-chip-name').some(name => name.textContent === 'メニュー'));
    assert.ok(walk(appChips, e => e.className === 'type-chip-name').some(name => name.textContent === 'メニュー'));
  });

  test('macro step select hides menu option in the common profile and shows it in app profiles', () => {
    const seq = { type: 'sequence', steps: [{ type: 'key', key: 'KeyA', mods: [], hold: false }] };
    const baseCtx = {
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: { tryAction: async () => {} },
      recording: { get: () => null, set: () => {} },
    };

    const commonBody = actionBody(seq, { ...baseCtx, isCommonProfile: true });
    const commonOpts = walk(commonBody, e => e.tag === 'option').map(o => o.value);
    assert.ok(!commonOpts.includes('menu'));

    const appBody = actionBody(seq, { ...baseCtx, isCommonProfile: false, profileApp: 'Finder', profileAppLabel: 'Finder' });
    const appOpts = walk(appBody, e => e.tag === 'option').map(o => o.value);
    assert.ok(appOpts.includes('menu'));
  });

  test('app-specific menu editor displays fixed app name without an app selector dropdown', () => {
    const menu = { type: 'menu', path: ['ファイル', '新規'] };
    const body = actionBody(menu, {
      isCommonProfile: false,
      profileApp: 'CLIPStudioPaint',
      profileAppLabel: 'CLIP STUDIO PAINT',
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: { runningApps: async () => [], appMenus: async () => [], tryAction: async () => {} },
      recording: { get: () => null, set: () => {} },
    });

    assert.equal(walk(body, e => hasClass(e, 'menu-app-btn')).length, 0);
    assert.equal(walk(body, e => hasClass(e, 'menu-app-list')).length, 0);
    const fixed = walk(body, e => hasClass(e, 'menu-app-fixed'));
    assert.equal(fixed.length, 1);
    const nameEl = walk(fixed[0], e => hasClass(e, 'menu-app-name'))[0];
    assert.equal(nameEl.textContent, 'CLIP STUDIO PAINT');
  });

  test('legacy menu action in the common profile shows guidance text without picker or try button', () => {
    const menu = { type: 'menu', path: ['ファイル', '保存'] };
    const body = actionBody(menu, {
      isCommonProfile: true,
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: {},
      recording: { get: () => null, set: () => {} },
    });

    const texts = walk(body, e => e.tag === 'p').map(p => p.textContent);
    assert.ok(texts.includes(COMMON_MENU_MESSAGE));
    assert.equal(walk(body, e => hasClass(e, 'menu-picker')).length, 0);
    assert.equal(walk(body, e => e.tag === 'button' && e.textContent === '試す').length, 0);
  });

  test('Windows hides menu action in both single and macro editors even for app-specific profiles', () => {
    assert.equal(isMenuAllowed({ isCommonProfile: false, isMacos: true }), true);
    assert.equal(isMenuAllowed({ isCommonProfile: true, isMacos: true }), false);
    assert.equal(isMenuAllowed({ isCommonProfile: false, isMacos: false }), false);
    assert.equal(isMenuAllowed({ isCommonProfile: true, isMacos: false }), false);

    const winChips = typeChips(null, () => {}, null, {
      allowMenu: isMenuAllowed({ isCommonProfile: false, isMacos: false }),
    });
    assert.ok(!walk(winChips, e => e.tag === 'button').some(b => b.textContent === 'メニュー'));

    const seq = { type: 'sequence', steps: [{ type: 'key', key: 'KeyA', mods: [], hold: false }] };
    const winSeqBody = actionBody(seq, {
      isCommonProfile: false,
      isMacos: false,
      profileApp: 'Notepad',
      profileAppLabel: 'メモ帳',
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: { tryAction: async () => {} },
      recording: { get: () => null, set: () => {} },
    });
    const winOpts = walk(winSeqBody, e => e.tag === 'option').map(o => o.value);
    assert.ok(!winOpts.includes('menu'));

    const winMenuBody = actionBody({ type: 'menu', path: ['ファイル', '保存'] }, {
      isCommonProfile: false,
      isMacos: false,
      profileApp: 'Notepad',
      profileAppLabel: 'メモ帳',
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: {},
      recording: { get: () => null, set: () => {} },
    });
    const winTexts = walk(winMenuBody, e => e.tag === 'p').map(p => p.textContent);
    assert.ok(winTexts.includes(WINDOWS_MENU_MESSAGE));
    assert.equal(walk(winMenuBody, e => hasClass(e, 'menu-picker')).length, 0);
    assert.equal(walk(winMenuBody, e => e.tag === 'button' && e.textContent === '試す').length, 0);
  });

  test('enables Try for app-specific menus and macros and targets the app', async () => {
    const calls = [];
    const baseCtx = {
      isCommonProfile: false,
      isMacos: true,
      profileApp: 'CLIP STUDIO PAINT',
      profileAppLabel: 'CLIP STUDIO PAINT',
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: { tryAction: async (...args) => { calls.push(args); } },
      recording: { get: () => null, set: () => {} },
    };

    const menu = { type: 'menu', path: ['ファイル', '保存'] };
    const menuBody = actionBody(menu, baseCtx);
    const menuTry = walk(menuBody, e => e.tag === 'button' && e.textContent === '試す')[0];
    assert.ok(menuTry);
    assert.equal(menuTry.disabled, false);
    assert.match(menuTry.title, /対象アプリ/);
    await menuTry.listeners.get('click')();
    assert.deepEqual(calls, [[menu, 0, { isCommon: false, profileApp: baseCtx.profileApp }]]);

    const seqBody = actionBody({
      type: 'sequence',
      steps: [{ type: 'wait', ms: 100 }, { type: 'menu', path: ['ファイル', '保存'] }],
    }, baseCtx);
    const seqTry = walk(seqBody, e => e.tag === 'button' && e.textContent === '試す')[0];
    assert.ok(seqTry);
    assert.equal(seqTry.disabled, false);
    assert.match(seqTry.title, /5秒後/);

    // A macro with no menu remains available in common.
    const keySeqBody = actionBody({
      type: 'sequence',
      steps: [{ type: 'key', key: 'KeyS', mods: ['cmd'], hold: false }],
    }, { ...baseCtx, isCommonProfile: true, profileApp: null });
    const keySeqTry = walk(keySeqBody, e => e.tag === 'button' && e.textContent === '試す')[0];
    assert.ok(keySeqTry);
    assert.equal(keySeqTry.disabled, false);
  });

  test('Try runs what was just typed, and an emptied field is told from a wrong one', async () => {
    const calls = [], drafts = [], saved = [];
    const ctx = {
      isMacos: true,
      isCommonProfile: true,
      onChange: a => saved.push(typeof a === 'function' ? a(null) : a),
      onDraft: (...args) => drafts.push(args),
      toast: () => {},
      backend: { tryAction: async a => { calls.push(a.url); } },
      recording: { get: () => null, set: () => {} },
    };
    const body = actionBody({ type: 'url', url: 'https://old.example/' }, ctx);
    const input = walk(body, e => e.attrs?.get('aria-label') === '開くURL')[0];
    const type = v => { input.value = v; input.listeners.get('change')(); };
    const press = () => walk(body, e => e.tag === 'button' && e.textContent === '試す')[0].listeners.get('click')();
    type('https://new.example/');
    await press();
    assert.deepEqual([calls, saved.at(-1).url], [['https://new.example/'], 'https://new.example/']);
    type('not a url');
    type('');
    assert.deepEqual(drafts.map(d => d[1]), [false, true]);
    await press();
    assert.equal(calls.length, 1, 'nothing runs once it is empty');
  });

  test('another kind under 「開く」 stops what was there, and going back brings it again', () => {
    const sent = [];
    const ctx = { onChange: a => sent.push(['save', a]), onDraft: (a, emptied) => sent.push([emptied ? 'stop' : 'draft', a]), toast() {}, backend: {} };
    /** Presses each chip in turn, or types into the field, drawing again what came of it. */
    const go = (action, ...steps) => {
      for (const step of steps) {
        const body = actionBody(action, ctx);
        if (step.type !== undefined) {
          const input = walk(body, e => String(e.attrs?.get('aria-label')).startsWith('開く') && e.tag === 'input')[0];
          input.value = step.type;
          input.listeners.get('change')();
        } else walk(body, e => e.tag === 'button' && e.textContent === step)[0].listeners.get('click')();
        const [, a] = sent.at(-1);
        action = typeof a === 'function' ? a(action) : a;
      }
      return [sent.at(-1)[0], action];
    };
    const url = { type: 'url', url: 'https://example.com/' };
    const file = { type: 'open', target: '/a.txt' };
    const noFolder = { type: 'open', target: '', folder: true };
    assert.deepEqual(go(url, 'フォルダ'), ['stop', { ...noFolder, was: [url] }]);
    assert.deepEqual(go(url, 'フォルダ', 'URL'), ['save', url]);
    assert.deepEqual(go(url, 'フォルダ', 'アプリケーション・ファイル', 'URL'), ['save', url], 'by way of the third');
    assert.deepEqual(go(file, 'フォルダ', 'アプリケーション・ファイル'), ['save', file]);
    assert.deepEqual(go(url, 'フォルダ', { type: 'wrong' }, 'URL'), ['save', url], 'after something typed wrong');
    assert.deepEqual(go(url, { type: '' }, 'フォルダ', 'URL')[1], { type: 'url', url: '' }, 'taken out by hand');
    assert.deepEqual(go(url, { type: 'wrong' }, 'フォルダ', 'URL'), ['save', url], 'something wrong typed over it');
    const folder = { ...noFolder, target: '/d' };
    assert.deepEqual(go(url, 'フォルダ', { type: '/d' }), ['save', { ...folder, was: [url] }], 'also once the other is set');
    assert.deepEqual(go(url, 'フォルダ', { type: '/d' }, { type: '/e' }), ['save', { ...folder, target: '/e', was: [url] }]);
    assert.deepEqual(go(url, 'フォルダ', { type: '/d' }, 'URL'), ['save', { ...url, was: [folder] }]);
    assert.deepEqual(go(url, 'フォルダ', { type: '/d' }, 'URL', 'フォルダ'), ['save', { ...folder, was: [url] }]);
    assert.deepEqual(go(url, 'フォルダ', { type: '/d' }, { type: '' }, 'URL'), ['save', url], 'the folder was taken out by hand');
  });

  test('the kinds of 「Music」 and its two services do the same', () => {
    const sent = [];
    const ctx = { isMacos: true, onChange: a => sent.push(['save', a]), onDraft: (a, emptied) => sent.push([emptied ? 'stop' : 'draft', a]), toast() {}, backend: {} };
    const go = (action, ...names) => {
      for (const name of names) {
        walk(actionBody(action, ctx), e => e.tag === 'button' && (e.textContent === name || e.attrs?.get('aria-label') === name))[0].listeners.get('click')();
        const [, a] = sent.at(-1);
        action = typeof a === 'function' ? a(action) : a;
      }
      return [sent.at(-1)[0], action];
    };
    const song = { type: 'music', service: 'spotify', id: 'a'.repeat(22), name: 'S', artist: 'A' };
    const none = service => ({ type: 'music', service, id: '', name: '', artist: '' });
    assert.deepEqual(go(song, '効果音'), ['stop', { type: 'sound', id: '', was: [song] }]);
    assert.deepEqual(go(song, '効果音', '曲'), ['save', song]);
    assert.deepEqual(go(song, '音量', '効果音', '曲'), ['save', song]);
    assert.deepEqual(go(song, 'Apple Music'), ['stop', { ...none('appleMusic'), was: [song] }]);
    assert.deepEqual(go(song, 'Apple Music', 'Spotify'), ['save', song]);
    assert.deepEqual(go(song, 'Apple Music', '効果音', '曲'), ['save', song], 'the song, whichever service was looked at last');
    const play = { type: 'media', key: 'playPause' };
    assert.deepEqual(go(play, '効果音', '曲'), ['save', play]);
    assert.deepEqual(go(song, '再生 / 停止'), ['save', { ...play, was: [song] }], 'a key in place of the song');
    assert.deepEqual(go(song, '再生 / 停止', 'Spotify'), ['save', { ...song, was: [play] }]);
    const up = { type: 'media', key: 'volumeUp' };
    assert.deepEqual(go(up, '曲', '音量'), ['save', up]);
    assert.deepEqual(go(song, '曲をクリア'), ['stop', none('spotify')]);
  });

  test('normalizeAppId matches config.rs rules and resolves running app with path or extension', async () => {
    assert.equal(normalizeAppId('/Applications/CLIP STUDIO.app/'), 'clip studio');
    assert.equal(normalizeAppId('C:\\Program Files\\Photoshop.EXE'), 'photoshop');
    assert.equal(normalizeAppId('  Safari.app  '), 'safari');

    let calledPid = null;
    actionBody({ type: 'menu', path: [] }, {
      isCommonProfile: false,
      isMacos: true,
      profileApp: '/Applications/Safari.app',
      profileAppLabel: 'Safari',
      onChange: () => {},
      onDraft: () => {},
      toast: () => {},
      backend: {
        runningApps: async () => [{ pid: 42, name: 'Safari', label: 'Safari', icon: null }],
        appMenus: async pid => {
          calledPid = pid;
          return [{ title: 'ファイル', enabled: true, children: [{ title: '新規', enabled: true, children: [] }] }];
        },
        tryAction: async () => {},
      },
      recording: { get: () => null, set: () => {} },
    });
    await new Promise(r => setTimeout(r, 0));
    assert.equal(calledPid, 42);
  });

  test('aborting shortcut recording does not save or clobber a newer recording', async () => {
    const hadWindow = Object.prototype.hasOwnProperty.call(globalThis, 'window');
    const prevWindow = globalThis.window;
    const winListeners = new Map();
    globalThis.window = {
      addEventListener(type, fn) {
        if (!winListeners.has(type)) winListeners.set(type, new Set());
        winListeners.get(type).add(fn);
      },
      removeEventListener(type, fn) {
        winListeners.get(type)?.delete(fn);
      },
    };
    try {
      let activeRecording = null;
      let onChangeCalls = 0;
      let onDraftCalls = 0;
      const body = actionBody({ type: 'key', key: 'KeyZ', mods: ['cmd'], hold: false }, {
        isCommonProfile: false,
        isMacos: true,
        onChange: () => { onChangeCalls += 1; },
        onDraft: () => { onDraftCalls += 1; },
        toast: () => {},
        backend: { tryAction: async () => {} },
        recording: {
          get: () => activeRecording,
          set: c => { activeRecording = c; },
        },
      });
      const recBtn = walk(body, e => hasClass(e, 'shortcut'))[0];
      assert.ok(recBtn);
      // FakeEl needs classList.add / remove for keyEditor recording toggle.
      recBtn.classList.add = cls => recBtn.classList.toggle(cls, true);
      recBtn.classList.remove = cls => recBtn.classList.toggle(cls, false);

      // Start recording.
      const clickHandler = recBtn.listeners.get('click');
      const run1 = clickHandler();
      assert.ok(activeRecording, 'recording controller should be registered');
      assert.equal(winListeners.get('keydown')?.size, 1);

      // Simulate profile/tab/device change stopping recording and starting another before microtask settles.
      const firstCtrl = activeRecording;
      const newerCtrl = new AbortController();
      firstCtrl.abort();
      activeRecording = newerCtrl;
      await run1;

      assert.equal(onChangeCalls, 0, 'aborting recording must not call onChange/save');
      assert.equal(onDraftCalls, 0, 'aborting recording must not call onDraft');
      assert.equal(activeRecording, newerCtrl, 'aborted recording finally must not clear a newer recording');
      assert.equal(winListeners.get('keydown')?.size ?? 0, 0, 'window keydown listener must be removed on abort');
      assert.equal(winListeners.get('keyup')?.size ?? 0, 0, 'window keyup listener must be removed on abort');
      assert.ok(!hasClass(recBtn, 'recording'), 'recording class must be removed on abort');
    } finally {
      if (hadWindow) globalThis.window = prevWindow;
      else delete globalThis.window;
    }
  });

  test('cancelCountdown aborts Try and mouse position countdowns without firing', async () => {
    let tryCalls = 0;
    let mousePosCalls = 0;
    let changeCalls = 0;
    const baseCtx = {
      isCommonProfile: false,
      isMacos: true,
      onChange: () => { changeCalls += 1; },
      onDraft: () => {},
      toast: () => {},
      backend: {
        tryAction: async () => { tryCalls += 1; },
        mousePosition: async () => { mousePosCalls += 1; return { x: 10, y: 20, display: { x: 0, y: 0, w: 1920, h: 1080 } }; },
      },
      recording: { get: () => null, set: () => {} },
    };

    const seqBody = actionBody({
      type: 'sequence',
      steps: [{ type: 'key', key: 'KeyS', mods: ['cmd'], hold: false }],
    }, baseCtx);
    const tryBtn = walk(seqBody, e => e.tag === 'button' && e.textContent === '試す')[0];
    assert.ok(tryBtn);
    const tryRun = tryBtn.listeners.get('click')();
    assert.equal(cancelCountdown(), true, 'Esc can tell a countdown was running');
    await tryRun;
    assert.equal(cancelCountdown(), false, 'nothing left to cancel');
    assert.equal(tryCalls, 0, 'cancelled Try countdown must not call tryAction');
    assert.equal(tryBtn.textContent, '試す');

    for (const action of [{ type: 'memo' }, { type: 'wip' }, { type: 'open', target: '/Applications/Safari.app' }, { type: 'url', url: 'https://example.com' }]) {
      tryCalls = 0;
      const open = walk(actionBody(action, baseCtx), e => e.tag === 'button' && e.textContent === '試す')[0];
      await open.listeners.get('click')();
      assert.equal(tryCalls, 1, `${action.type} opens at once, without the countdown`);
    }
    tryCalls = 0;

    const mouseBody = actionBody({ type: 'mouse', x: null, y: null, button: 'left', clicks: 1 }, baseCtx);
    const recBtn = walk(mouseBody, e => e.tag === 'button' && e.textContent === 'クリックする位置を設定')[0];
    assert.ok(recBtn);
    const recRun = recBtn.listeners.get('click')();
    cancelCountdown();
    await recRun;
    assert.equal(mousePosCalls, 0, 'cancelled mouse position countdown must not query mousePosition');
    assert.equal(changeCalls, 0, 'cancelled mouse position countdown must not save coordinates');
    assert.equal(recBtn.textContent, 'クリックする位置を設定');
  });

  test('Patty comes to the front once a position is recorded, not when that failed or was cancelled', async () => {
    const record = async (mousePosition, { cancel = false } = {}) => {
      const log = [];
      const body = actionBody(blankAction('mouse'), {
        isMacos: true,
        onChange: a => log.push(['save', a(null).x]),
        onDraft() {},
        toast: () => log.push(['toast']),
        backend: { mousePosition, showMain: async () => { log.push(['front']); } },
        recording: { get: () => null, set() {} },
      });
      const real = globalThis.setTimeout;
      globalThis.setTimeout = (f, _ms, ...args) => real(f, 0, ...args);
      try {
        const run = walk(body, e => e.tag === 'button' && e.textContent === 'クリックする位置を設定')[0].listeners.get('click')();
        if (cancel) cancelCountdown();
        await run;
      } finally {
        globalThis.setTimeout = real;
      }
      return log;
    };
    const at = async () => ({ x: 10, y: 20, display: { x: 0, y: 0, w: 1920, h: 1080 } });
    assert.deepEqual(await record(at), [['save', 10], ['front']]);
    assert.deepEqual(await record(async () => { throw new Error('no'); }), [['toast']]);
    assert.deepEqual(await record(at, { cancel: true }), []);
    // Esc while the position is being read.
    assert.deepEqual(await record(async () => { cancelCountdown(); return at(); }), []);
  });

  test('wait step uses 待機 label and actionText', () => {
    const waitType = availableStepTypes().find(t => t.id === 'wait');
    assert.ok(waitType);
    assert.equal(waitType.name, '待機');
    assert.equal(actionText({ type: 'wait', ms: 300 }), '0.3秒待機');
  });

  test('mouse actionText, blankAction, and isComplete handle point and cursor modes', () => {
    const blank = blankAction('mouse');
    assert.equal(blank.at, 'cursor');
    assert.equal(isComplete(blank), true);
    assert.equal(isComplete({ type: 'mouse', at: 'point', x: null, y: null, button: 'left', clicks: 1 }), false);
    assert.equal(isComplete({ type: 'mouse', at: 'point', x: 10, y: 20, button: 'left', clicks: 1 }), true);
    assert.equal(isComplete({ type: 'mouse', x: 10, y: 20, button: 'left', clicks: 1 }), true);
    assert.equal(isComplete({ type: 'mouse', at: 'cursor', x: null, y: null, button: 'left', clicks: 1 }), true);
    assert.equal(isComplete({ type: 'mouse', at: 'cursor', button: 'left', clicks: 1 }), true);

    assert.equal(actionText({ type: 'mouse', at: 'point', x: 10, y: 20, button: 'left', clicks: 1 }), 'クリック');
    assert.equal(actionText({ type: 'mouse', at: 'cursor', button: 'left', clicks: 1 }), 'その場でクリック');
    assert.equal(actionText({ type: 'mouse', at: 'cursor', button: 'right', clicks: 1 }), 'その場で右クリック');
    assert.equal(actionText({ type: 'mouse', at: 'cursor', button: 'middle', clicks: 1 }), 'その場で中クリック');
    assert.equal(actionText({ type: 'mouse', at: 'cursor', button: 'left', clicks: 2 }), 'その場でダブルクリック');
    assert.equal(actionText({ type: 'mouse', at: 'cursor', button: 'right', clicks: 2 }), 'その場で右ダブルクリック');
  });

  test('mouseEditor clicks in place until a position is set, and × goes back to that', () => {
    const changes = [];
    const drafts = [];
    const baseCtx = {
      isCommonProfile: false,
      isMacos: true,
      onChange: a => changes.push(typeof a === 'function' ? a(null) : a),
      onDraft: a => drafts.push(a),
      toast: () => {},
      backend: { tryAction: async () => {}, mousePosition: async () => ({ x: 10, y: 20, display: { x: 0, y: 0, w: 1920, h: 1080 } }) },
      recording: { get: () => null, set: () => {} },
    };
    const button = (body, f) => walk(body, e => e.tag === 'button' && f(e))[0];
    const shows = (body, text) => walk(body, e => e.textContent === text).length > 0;

    // Nothing set: no coordinates and no way to clear them, but it can be tried and saved as it is
    const cursorBody = actionBody(blankAction('mouse'), baseCtx);
    assert.ok(button(cursorBody, e => e.textContent === 'クリックする位置を設定'));
    assert.ok(button(cursorBody, e => e.textContent === '試す'));
    assert.equal(button(cursorBody, e => e.title === 'クリックする位置をクリア'), undefined);
    button(cursorBody, e => e.title === '中クリック').listeners.get('click')();
    assert.equal(changes.at(-1).button, 'middle');
    assert.equal(changes.at(-1).at, 'cursor');

    // A saved position, with and without `at` (v0.1.0)
    for (const at of [{ at: 'point' }, {}]) {
      const body = actionBody({ type: 'mouse', ...at, x: 10, y: 20, button: 'right', clicks: 2 }, baseCtx);
      assert.ok(shows(body, 'x 10 / y 20'));
      assert.ok(button(body, e => e.textContent === '設定し直す'));
      button(body, e => e.title === 'クリックする位置をクリア').listeners.get('click')();
      assert.deepEqual(changes.at(-1), { type: 'mouse', at: 'cursor', x: null, y: null, button: 'right', clicks: 2 });
    }
    // The display a position was recorded on leaves with it (B-03)
    const onDisplay = actionBody({ type: 'mouse', at: 'point', x: 10, y: 20, display: { x: 0, y: 0, w: 1920, h: 1080 }, button: 'left', clicks: 1 }, baseCtx);
    button(onDisplay, e => e.title === 'クリックする位置をクリア').listeners.get('click')();
    assert.deepEqual(changes.at(-1), { type: 'mouse', at: 'cursor', x: null, y: null, button: 'left', clicks: 1 });
    assert.equal(drafts.length, 0);
  });

  test('isBindingEmpty preserves tap-only or long-only iconImage bindings and treats all-empty as empty', () => {
    const id = '0123456789abcdef0123456789abcdef';
    assert.equal(isBindingEmpty(null), true);
    assert.equal(isBindingEmpty({}), true);
    assert.equal(isBindingEmpty({ iconImage: id }), false);
    assert.equal(isBindingEmpty({ longIconImage: id }), false);
    assert.equal(isBindingEmpty({ icon: 'brush' }), false);
  });

  test('createBindingSaveQueue serializes same-key saves so action/icon edits keep title and highlight', async () => {
    const enqueue = createBindingSaveQueue();
    let stored = { press: { type: 'key', key: 'KeyE', mods: [], hold: false } };
    let releaseFirst;
    const firstGate = new Promise(r => { releaseFirst = r; });

    // Simulate title + highlight blur save still in flight while user clicks option modifier chip
    const p1 = enqueue('common\0fm1/key.54', async () => {
      const next = { ...stored, label: 'EXPORT', highlight: '#FF8800', highlightStart: 0, highlightEnd: 6 };
      await firstGate;
      stored = next;
    });
    const p2 = enqueue('common\0fm1/key.54', async () => {
      const next = { ...stored, press: { type: 'key', key: 'KeyE', mods: ['alt'], hold: false } };
      stored = next;
    });
    const p3 = enqueue('common\0fm1/key.54', async () => {
      const next = { ...stored, icon: 'save' };
      stored = next;
    });

    releaseFirst();
    await Promise.all([p1, p2, p3]);
    assert.equal(stored.label, 'EXPORT');
    assert.equal(stored.highlight, '#FF8800');
    assert.equal(stored.highlightStart, 0);
    assert.equal(stored.highlightEnd, 6);
    assert.deepEqual(stored.press.mods, ['alt']);
    assert.equal(stored.icon, 'save');
  });

  test('task 58 (4-c): quick successive modifier chips and hold apply onto the latest action', async () => {
    const enqueue = createBindingSaveQueue();
    let stored = { press: { type: 'key', key: 'KeyE', mods: [], hold: false } };
    const ctx = {
      isCommonProfile: false,
      isMacos: true,
      allowHold: true,
      toast: () => {},
      backend: { tryAction: async () => {} },
      recording: { get: () => null, set: () => {} },
      onDraft: () => {},
      // Same shape as slotEditor: the updater runs inside the queue against the latest saved action.
      onChange: a => { saves.push(enqueue('k', async () => {
        await new Promise(r => setTimeout(r, 5));
        const next = typeof a === 'function' ? a(stored.press) : a;
        stored = { ...stored, press: next };
      })); },
    };
    const saves = [];
    // Both chips come from the same render (no re-render between clicks).
    const body = actionBody(stored.press, ctx);
    const chip = label => walk(body, e => e.tag === 'button' && e.textContent.includes(label))[0];
    chip('option').listeners.get('click')();
    chip('shift').listeners.get('click')();
    const hold = walk(body, e => e.tag === 'input')[0] ?? body.children.find(e => hasClass(e, 'hold-check'))?.querySelector('input');
    if (hold) {
      hold.checked = true;
      hold.listeners.get('change')?.();
    }
    await Promise.all(saves);
    assert.deepEqual([...stored.press.mods].sort(), ['alt', 'shift']);
  });

  test('task 58 (4-d): multi-key queue entries wait for pending title saves and flushAll waits for all', async () => {
    const enqueue = createBindingSaveQueue();
    const order = [];
    let release;
    const gate = new Promise(r => { release = r; });
    enqueue('p\0a', async () => { await gate; order.push('title-a'); });
    const swap = enqueue(['p\0a', 'p\0b'], async () => { order.push('swap'); });
    const later = enqueue('p\0b', async () => { order.push('title-b'); });
    const all = enqueue.flushAll().then(() => order.push('flushed'));
    await new Promise(r => setTimeout(r, 10));
    assert.deepEqual(order, []);
    release();
    await Promise.all([swap, later, all]);
    assert.deepEqual(order.slice(0, 3), ['title-a', 'swap', 'title-b']);
  });

  test('macro edits made before the list is drawn again reach the step that was clicked', () => {
    const text = t => ({ type: 'text', text: t });
    const start = { type: 'sequence', steps: [text('A'), text('B'), text('C')] };
    const edit = clicks => {
      let stored = start;
      const body = actionBody(start, {
        isCommonProfile: false,
        isMacos: true,
        toast: () => {},
        backend: { tryAction: async () => {}, mousePosition: async () => ({ x: 0, y: 0, display: { x: 0, y: 0, w: 1920, h: 1080 } }) },
        recording: { get: () => null, set: () => {} },
        onDraft: a => { stored = a; },
        onChange: a => { stored = typeof a === 'function' ? a(stored) : a; },
      });
      for (const [title, i] of clicks) walk(body, e => e.tag === 'button' && e.title === title)[i].listeners.get('click')();
      return stored.steps.map(s => s.text).join('');
    };
    assert.equal(edit([['下へ', 0], ['STEPを削除', 1]]), 'AC');
    assert.equal(edit([['STEPを削除', 0], ['STEPを削除', 2]]), 'B');
    assert.equal(edit([['STEPを削除', 1], ['STEPを削除', 1]]), 'AC');
    assert.equal(edit([['下へ', 0], ['下へ', 0]]), 'BCA');
    assert.equal(edit([['STEPを削除', 2], ['下へ', 1]]), 'AB');
  });

  test('task 60 (1): completing a macro draft with 2 added steps preserves intermediate steps with no null/undefined', async () => {
    const enqueue = createBindingSaveQueue();
    const drafts = new Map();
    const dk = 'fm1/key.54|press';
    let stored = { press: { type: 'sequence', steps: [{ type: 'text', text: 'A' }] } };

    const makeCtx = () => ({
      isCommonProfile: false,
      isMacos: true,
      allowHold: false,
      toast: () => {},
      backend: { tryAction: async () => {}, mousePosition: async () => ({ x: 10, y: 20, display: { x: 0, y: 0, w: 1920, h: 1080 } }) },
      recording: { get: () => null, set: () => {} },
      onDraft: a => { drafts.set(dk, a); },
      onChange: a => enqueue(dk, async () => {
        const next = applyActionUpdate(a, stored.press, drafts.get(dk));
        stored = { ...stored, press: next };
        drafts.delete(dk);
      }),
    });

    const renderCurrent = () => actionBody(drafts.get(dk) ?? stored.press, makeCtx());

    // Add 2 new steps (draft now has 3 steps, last 2 incomplete)
    let body = renderCurrent();
    walk(body, e => e.tag === 'button' && e.textContent.includes('STEPを追加'))[0].listeners.get('click')();
    body = renderCurrent();
    walk(body, e => e.tag === 'button' && e.textContent.includes('STEPを追加'))[0].listeners.get('click')();
    assert.equal(drafts.get(dk).steps.length, 3);

    // Change steps 2 and 3 to text
    body = renderCurrent();
    const selects1 = walk(body, e => e.tag === 'select');
    selects1[1].value = 'text';
    selects1[1].listeners.get('change')();
    body = renderCurrent();
    const selects2 = walk(body, e => e.tag === 'select');
    selects2[2].value = 'text';
    selects2[2].listeners.get('change')();

    // Fill step 2 with 'B' (still incomplete because step 3 is empty -> stays in draft)
    body = renderCurrent();
    const areas1 = walk(body, e => e.tag === 'textarea');
    areas1[1].value = 'B';
    areas1[1].listeners.get('change')();
    assert.equal(drafts.get(dk).steps[1].text, 'B');

    // Fill step 3 with 'C' (now complete -> saves via queue against draft, NOT stale 1-step saved value)
    body = renderCurrent();
    const areas2 = walk(body, e => e.tag === 'textarea');
    areas2[2].value = 'C';
    areas2[2].listeners.get('change')();
    await enqueue.flushAll();

    assert.equal(drafts.has(dk), false);
    assert.equal(stored.press.steps.length, 3);
    assert.ok(stored.press.steps.every(s => s != null), `steps must not contain null/undefined: ${JSON.stringify(stored.press.steps)}`);
    assert.deepEqual(stored.press.steps.map(s => s.text), ['A', 'B', 'C']);

    // Reorder (move step 3 up) and delete step 1 preserve all remaining steps cleanly
    body = renderCurrent();
    const upBtns = walk(body, e => e.tag === 'button' && e.title === '上へ');
    upBtns[2].listeners.get('click')();
    await enqueue.flushAll();
    assert.deepEqual(stored.press.steps.map(s => s.text), ['A', 'C', 'B']);

    // Type-change draft (key -> mouse -> unfinished position -> right click -> position cleared) keeps the right-click setting
    let mouseStored = { longPress: { type: 'key', key: 'KeyA', mods: [], hold: false } };
    const ldk = 'fm1/key.54|longPress';
    drafts.set(ldk, { ...blankAction('mouse'), at: 'point' });
    const mouseCtx = {
      isCommonProfile: false,
      isMacos: true,
      allowHold: false,
      toast: () => {},
      backend: { tryAction: async () => {}, mousePosition: async () => ({ x: 10, y: 20, display: { x: 0, y: 0, w: 1920, h: 1080 } }) },
      recording: { get: () => null, set: () => {} },
      onDraft: a => { drafts.set(ldk, a); },
      onChange: a => enqueue(ldk, async () => {
        mouseStored = { ...mouseStored, longPress: applyActionUpdate(a, mouseStored.longPress, drafts.get(ldk)) };
        drafts.delete(ldk);
      }),
    };
    let mBody = actionBody(drafts.get(ldk), mouseCtx);
    walk(mBody, e => e.tag === 'button' && e.title === '右クリック')[0].listeners.get('click')();
    assert.equal(drafts.get(ldk).button, 'right');
    mBody = actionBody(drafts.get(ldk), mouseCtx);
    mouseCtx.onChange(prev => ({ ...prev, at: 'cursor' }));
    await enqueue.flushAll();
    assert.equal(mouseStored.longPress.type, 'mouse');
    assert.equal(mouseStored.longPress.at, 'cursor');
    assert.equal(mouseStored.longPress.button, 'right');
  });

  test('task 72: URL under the open action, host display, validation, macro step, and editor trim/error', () => {
    // 1) URL and folder are kinds of Open, not types of their own
    const appTypes = availableActionTypes({ allowMenu: true }).map(t => t.id);
    assert.ok(appTypes.includes('open') && !appTypes.includes('url'));
    const stepTypes = availableStepTypes({ allowMenu: true }).map(t => t.id);
    assert.ok(stepTypes.includes('open') && !stepTypes.includes('url'));
    assert.equal(typeChips('url', () => {}, null).children[0].children.at(-1).textContent, '開く');
    const kinds = a => {
      const drafts = [];
      const chips = actionBody(a, { onChange() {}, onDraft: d => drafts.push(d), toast() {}, backend: {} }).children[0].children;
      return { on: chips.find(c => c.className.includes(' on'))?.textContent, pick: name => { chips.find(c => c.textContent === name).listeners.get('click')(); return drafts.at(-1); } };
    };
    assert.equal(kinds({ type: 'open', target: '/a.app' }).on, 'アプリケーション・ファイル');
    assert.equal(kinds({ type: 'open', target: '/a', folder: true }).on, 'フォルダ');
    assert.equal(kinds({ type: 'url', url: 'https://example.com' }).on, 'URL');
    assert.deepEqual(kinds(blankAction('open')).pick('URL'), { type: 'url', url: '' });
    assert.deepEqual(kinds(blankAction('open')).pick('フォルダ'), { type: 'open', target: '', folder: true });

    // 2) Hostname display (strips www., falls back to 'URL')
    assert.equal(actionText({ type: 'url', url: 'https://www.youtube.com/watch?v=abc&t=83s' }), 'youtube.com');
    assert.equal(actionText({ type: 'url', url: 'https://youtu.be/abc?t=83' }), 'youtu.be');
    assert.equal(urlHostName('not-a-url'), 'URL');
    assert.equal(urlHostName(''), 'URL');
    assert.equal(urlHostName('javascript:alert(1)'), 'URL');

    // 3) Validation and isComplete (accepts http/https with ?/&/#; rejects missing scheme / user@ / bad schemes)
    const blank = blankAction('url');
    assert.deepEqual(blank, { type: 'url', url: '' });
    assert.equal(isComplete(blank), false);
    assert.equal(isComplete({ type: 'url', url: 'https://www.youtube.com/watch?v=abc&t=83s#ch1' }), true);
    assert.equal(isComplete({ type: 'url', url: 'HTTP://youtu.be/abc?t=83' }), true);
    assert.equal(isComplete({ type: 'url', url: 'youtube.com/watch?v=abc' }), false);
    assert.equal(isComplete({ type: 'url', url: 'https://user:pass@example.com/' }), false);
    assert.equal(isComplete({ type: 'url', url: 'file:///etc/passwd' }), false);
    assert.equal(isComplete({ type: 'url', url: 'javascript:alert(1)' }), false);
    assert.ok(validateUrl('youtube.com') !== null);

    // 4) Macro containing a URL step (and imported profile JSON shape)
    const macro = {
      type: 'sequence',
      steps: [{ type: 'url', url: 'https://youtu.be/abc?t=83' }],
    };
    assert.equal(isComplete(macro), true);
    assert.equal(actionText(macro), 'マクロ 1');

    // 5) URL editor has a single input with placeholder https://, trims whitespace, sets title, and errors on missing scheme
    let saved = null;
    let drafted = null;
    const toasts = [];
    const ctx = {
      onChange: fn => { saved = typeof fn === 'function' ? fn(blank) : fn; },
      onDraft: d => { drafted = d; },
      toast: msg => { toasts.push(msg); },
      recording: { get: () => null, set: () => {} },
    };
    const body = actionBody(blank, ctx);
    assert.equal(body.children.length, 4);
    assert.equal(body.children[2].hidden, true);
    assert.equal(body.children[3].textContent, '試す');
    const input = body.children[1];
    assert.equal(input.tag, 'input');
    assert.equal(input.placeholder, 'https://');

    // Missing scheme -> said under the field, not auto-fixed, kept as draft
    input.value = '  youtube.com/watch?v=abc  ';
    input.listeners.get('change')();
    assert.equal(input.value, 'youtube.com/watch?v=abc');
    assert.equal(saved, null);
    assert.deepEqual(drafted, { type: 'url', url: 'youtube.com/watch?v=abc' });
    assert.equal(hasClass(walk(body, e => hasClass(e, 'field-problem'))[0], 'is-off'), false);
    assert.deepEqual(toasts, []);

    // Valid URL with surrounding spaces -> trimmed, title set, saved verbatim with query/fragment
    input.value = '  https://www.youtube.com/watch?v=abc&t=83s#p1  ';
    input.listeners.get('change')();
    assert.equal(input.value, 'https://www.youtube.com/watch?v=abc&t=83s#p1');
    assert.equal(input.title, 'https://www.youtube.com/watch?v=abc&t=83s#p1');
    assert.deepEqual(saved, { type: 'url', url: 'https://www.youtube.com/watch?v=abc&t=83s#p1' });
  });
});


test('a macro does what is on screen: a step still to be set is left out, and nothing of what it was runs', async () => {
  const { blankAction, changedAction, chooseKind, forElsewhere, isBindingEmpty, runningMacro, sameAction, unfinished } = await import('../src/js/actions-ui.js');
  const text = t => ({ type: 'text', text: t });
  const [a, b, wait] = [text('a'), text('b'), { type: 'wait', ms: 300 }];
  const empty = () => blankAction('key');
  const macro = (...steps) => ({ type: 'sequence', steps });
  const steps = (...shown) => runningMacro(macro(...shown))?.steps ?? null;
  const type = (step, t) => chooseKind(step, blankAction(t), x => (x.type === 'url' ? 'open' : x.type) === t);

  assert.deepEqual(steps(a, b, empty()), [a, b], 'a new one does not hold back the others');
  assert.equal(steps(empty()), null);
  const changing = changedAction(b, type(b, 'key'));
  assert.deepEqual(steps(a, changing, wait), [a, wait], 'another type was chosen');
  assert.equal(steps(changing), null);
  assert.deepEqual(type(changing, 'text'), b, 'and back');
  assert.deepEqual(type(type(changing, 'open'), 'text'), b, 'by way of a third');
  assert.deepEqual(type(type(b, 'mouse'), 'text'), b, 'also from one that is ready as it is');
  assert.deepEqual(steps(a, changedAction(b, text(''))), [a], 'its text was taken out');
  assert.equal(chooseKind(text(''), blankAction('key')).was, undefined, 'nothing to go back to');

  // Something wrong typed over what is right: that goes on, and is what is kept.
  const wrong = changedAction(b, text('x'.repeat(101)));
  assert.deepEqual(steps(a, wrong), [a, b]);
  assert.deepEqual(steps(a, changedAction(wrong, text(''))), [a], 'and then taken out');
  assert.deepEqual(type(type(wrong, 'key'), 'text'), b);

  // Kept in the settings only while something is still to be set.
  assert.equal(unfinished(macro(a, b)), undefined);
  assert.equal(unfinished(macro(a, wrong)), undefined);
  assert.deepEqual(unfinished(macro(wrong, empty())), macro(b, empty()));
  assert.deepEqual(unfinished(macro(a, changing)), macro(a, changing));
  assert.equal(unfinished(empty()), undefined);
  // `~/…` is wrong as typed, and must not be a path that is right once it is read from the settings file.
  const home = target => macro(a, { type: 'open', target });
  assert.deepEqual(unfinished(home('~/a.txt')), home(' ~/a.txt'));
  assert.deepEqual(unfinished(home(' ~/a.txt')), home(' ~/a.txt'), 'read again');

  // Another button gets the steps still to be set, but not what they were.
  const { was, ...unset } = changing;
  assert.deepEqual(was, [b]);
  assert.deepEqual(forElsewhere({ press: macro(a), pressDraft: macro(a, changing) }), { press: macro(a), pressDraft: macro(a, unset) });
  const folder = chooseKind({ type: 'url', url: 'https://example.com/' }, { type: 'open', target: '', folder: true });
  assert.ok(isBindingEmpty(forElsewhere({ pressDraft: folder })));
  assert.ok(!isBindingEmpty({ pressDraft: folder }));

  // As the app gives it back: without `at` when it is a point.
  const click = { type: 'mouse', at: 'point', x: 1, y: 2, button: 'left', clicks: 1 };
  assert.ok(sameAction(macro(click), macro({ x: 1, y: 2, type: 'mouse' })));
  assert.ok(!sameAction(macro(click), macro({ ...click, at: 'cursor' })));
  assert.ok(!sameAction(macro(a, b), macro(b, a)));
  assert.ok(!sameAction(null, macro(a)));
});

test('an update that could not be written gives the same action when it is tried again', async () => {
  const { actionToSave, draftSaved } = await import('../src/js/actions-ui.js');
  const text = t => ({ type: 'text', text: t });
  const macro = (...steps) => ({ type: 'sequence', steps });
  const second = t => a => ({ ...a, steps: a.steps.map((s, i) => (i === 1 ? text(t) : s)) });
  const [saved, draft] = [macro(text('a')), macro(text('a'), text(''))];

  const next = actionToSave(second('b'), draft);
  assert.deepEqual(next(saved), macro(text('a'), text('b')));
  assert.deepEqual(next(macro({ text: 'a', type: 'text' })), macro(text('a'), text('b')), 'the same is saved');
  assert.deepEqual(next(macro(text('x'), text('y'))), macro(text('x'), text('b')), 'another edit was saved since');

  // Two edits in a row on one draft: the second goes on what the first one saved.
  const [one, two] = [actionToSave(second('b'), draft), actionToSave(a => ({ ...a, steps: [...a.steps, text('c')] }), draft)];
  const after = one(saved);
  draftSaved(draft);
  assert.deepEqual(two(after), macro(text('a'), text('b'), text('c')));
  assert.equal(actionToSave(null, draft)(saved), undefined);
});

test('until a macro is saved, the panel and the next edit go on what it is about to be', async () => {
  const { createMacrosOnTheWay } = await import('../src/js/actions-ui.js');
  const macro = (...steps) => ({ type: 'sequence', steps });
  const [saved, b, draft] = [macro('a', 'b'), macro('b'), macro('b', '')];
  const way = createMacrosOnTheWay();
  assert.equal(way.shown('s', undefined, saved), saved);
  assert.equal(way.shown('s', undefined, undefined), null);

  // A step was taken out; seen again before that is saved.
  const done = way.set('s', b, undefined);
  assert.equal(way.shown('s', undefined, saved), b);
  assert.equal(way.current('s', saved), b);
  assert.equal(way.current('other', saved), saved);
  assert.equal(way.shown('s', draft, saved), draft, 'a step still being filled in is newer');
  assert.equal(way.shown('s', draft, saved, true), b, 'one from the settings is older');

  // The draft was completed: it is older than what it became.
  const full = macro('b', 'c');
  way.set('s', full, draft);
  assert.equal(way.shown('s', draft, saved), full);
  done();
  assert.equal(way.current('s', saved), full, 'an earlier save that ends leaves the later one');

  // All ready ones were taken out, and the draft with the empty one is newer.
  const last = way.set('s', null, null);
  assert.equal(way.current('s', saved), null);
  assert.equal(way.shown('s', draft, saved), draft);
  assert.equal(way.shown('s', undefined, saved), null, 'the draft is gone with its profile');
  last();
  assert.equal(way.shown('s', undefined, saved), saved);
});

test('music action: macOS-only ♪ chip placed last, kept out of macros, completeness, text, and Spotify links', () => {
  assert.equal(availableActionTypes({ allowMusic: true }).at(-1).id, 'music');
  assert.equal(availableActionTypes({ allowMusic: true }).at(-1).title, 'Music');
  assert.ok(!availableActionTypes({}).some(t => t.id === 'music'));
  assert.ok(!availableStepTypes({}).some(t => t.id === 'music'));

  const blank = blankAction('music');
  assert.equal(isComplete(blank), false);
  assert.equal(isComplete({ ...blank, id: 'FA397C5A1F0E0805' }), false, 'Apple Music needs a title');
  const apple = { ...blank, id: 'FA397C5A1F0E0805', name: '魔法の扉', artist: 'a.s.a.' };
  assert.equal(isComplete(apple), true);
  assert.equal(actionText(apple), '♪ 魔法の扉');
  const id = '4cOdK2wGLETKBW3PvgPWqT';
  const sp = { ...blank, service: 'spotify', id };
  assert.equal(isComplete(sp), true);
  assert.equal(actionText(sp), '♪ Spotify');

  for (const ok of [
    `https://open.spotify.com/track/${id}?si=abc`, `https://open.spotify.com/intl-ja/track/${id}`, `spotify:track:${id}`, ` https://open.spotify.com/track/${id}\n`,
  ]) assert.deepEqual(spotifyTarget(ok), { kind: 'track', id }, ok);
  assert.deepEqual(spotifyTarget(`https://open.spotify.com/album/${id}`), { kind: 'album', id });
  assert.deepEqual(spotifyTarget(`https://open.spotify.com/intl-ja/playlist/${id}?si=1`), { kind: 'playlist', id });
  for (const bad of [
    '', 'abc', `https://open.spotify.com/artist/${id}`, `https://evil.example/track/${id}`, `https://open.spotify.com.evil.example/track/${id}`, `https://open.spotify.com/track/${id}x`,
  ]) assert.equal(spotifyTarget(bad), null, bad);
});

test('media keys: complete as picked, named, and shown under the ♪ chip', () => {
  for (const [key, name] of [['playPause', '再生 / 停止'], ['next', '次の曲'], ['previous', '前の曲'], ['shuffle', 'シャッフル'], ['repeat', 'リピート']]) {
    assert.equal(isComplete({ type: 'media', key }), true);
    assert.equal(actionText({ type: 'media', key }), name);
  }
  assert.equal(isComplete({ type: 'media', key: 'eject' }), false);
  assert.ok(!availableActionTypes({ allowMusic: true }).some(t => t.id === 'media'));
  const prevDocument = globalThis.document;
  globalThis.document = { createElement: tag => new FakeEl(tag) };
  try {
    assert.equal(typeChips('media', () => {}, null).children[0].title, 'Music');
    // Every type is there from the start: framed buttons with their names, then what Patty shows or plays itself as underlined names.
    let picked = null;
    const row = typeChips(null, t => { picked = t; }, null, { allowMusic: true, allowFloat: true });
    const [grid, links] = row.children;
    assert.deepEqual(grid.children.map(c => c.children.at(-1).textContent), ['ショートカット', 'メニュー', 'マウス', 'テキスト', '開く', 'マクロ']);
    assert.deepEqual(links.children.map(c => [c.className, c.children.at(-1).textContent]), [['link-btn type-link', 'フロートメモ'], ['link-btn type-link', 'WIP画像'], ['link-btn type-link', 'Music']]);
    grid.children[5].listeners.get('click')();
    assert.equal(picked, 'sequence');
    links.children[1].listeners.get('click')();
    assert.equal(picked, 'wip');
    // A knob takes only what is fine to repeat, and no links.
    assert.deepEqual(typeChips(null, () => {}, null, { allowMusic: true, allowFloat: true, knob: true }).children.map(c => c.children.length), [4]);
    assert.equal(typeChips('media', () => {}, null, { knob: true }).children[0].title, '音量');
    const rows = (action, isMacos) => actionBody(action, { isMacos, onChange() {}, onDraft() {}, toast() {}, backend: {} }).children[1].children;
    const labels = (action, isMacos) => rows(action, isMacos).flatMap(x => x.children ?? []).map(x => x.textContent);
    const keys = isMacos => rows(blankAction('media'), isMacos)[0].children.map(group => group.children.map(b => b.title));
    assert.deepEqual(keys(true), [['前の曲', '再生 / 停止', '次の曲'], ['シャッフル', 'リピート']]);
    assert.deepEqual(keys(false), [['前の曲', '再生 / 停止', '次の曲']]);
    const volumeRow = ctx => actionBody({ type: 'media', key: 'volumeUp' }, { onChange() {}, onDraft() {}, toast() {}, backend: {}, ...ctx }).children.at(-1).children[0].children.flatMap(d => d.children).map(b => [b.title, b.className.includes(' on')]);
    assert.deepEqual(volumeRow({}), [['音量 −', false], ['音量 +', true], ['ミュート', false]]);
    assert.deepEqual(volumeRow({ isKnob: true }), [['音量 −', false], ['音量 +', true]]);
    const macLabels = labels(blankAction('music'), true);
    assert.ok(macLabels.includes('Apple Music'));
    assert.ok(macLabels.includes('Spotify'));
    assert.ok(macLabels.includes('再生中の曲'));

    const winSpotify = { ...blankAction('music'), service: 'spotify' };
    const winRows = rows(winSpotify, false);
    const winLabels = labels(winSpotify, false);
    assert.ok(winLabels.includes('Spotify'), 'Windows shows Spotify');
    assert.ok(!winLabels.includes('Apple Music'), 'Windows hides Apple Music');
    assert.ok(!winLabels.includes('再生中の曲'), 'Windows hides current-track button');
    assert.ok(winRows.some(x => x.tag === 'input' && x.placeholder === 'Spotifyのリンク'));

    // Mac-authored Apple Music binding opened on Windows: no search input, no current-track button, Spotify chip + Try remain
    const macApple = { type: 'music', service: 'appleMusic', id: 'FA397C5A1F0E0805', name: '魔法の扉', artist: 'a.s.a.' };
    const winAppleRows = rows(macApple, false);
    const winAppleLabels = labels(macApple, false);
    assert.ok(!winAppleRows.some(x => x.tag === 'input'));
    assert.ok(!winAppleLabels.includes('Apple Music'));
    assert.ok(!winAppleLabels.includes('再生中の曲'));
    assert.ok(winAppleLabels.includes('Spotify'));
    assert.ok(winAppleLabels.includes('試す'));
  } finally {
    globalThis.document = prevDocument;
  }
});

test('task 95-D: createBindingMutationGuard allows normal re-renders and other keys while blocking stale mutated keys', async () => {
  const { createBindingMutationGuard } = await import('../src/js/actions-ui.js');
  const guard = createBindingMutationGuard();
  const keyA = 'common\0fm1/key.55';
  const keyB = 'common\0fm1/key.59';
  const keyOtherProfile = 'app:clip\0fm1/key.55';

  // (1) Normal re-renders do not change the per-key mutation version, so saves captured before a re-render still pass.
  const vA0 = guard.versionOf(keyA);
  const vB0 = guard.versionOf(keyB);
  const vOther0 = guard.versionOf(keyOtherProfile);
  assert.equal(guard.canSave(keyA, vA0), true);
  assert.equal(guard.canSave(keyB, vB0), true);

  // (2) During and after clear/paste/swap on keyA, stale editors captured at vA0 are rejected.
  const endMut = guard.beginMutation([keyA]);
  assert.equal(guard.canSave(keyA, vA0), false, 'stale editor must be blocked during mutation');
  const vA1 = guard.versionOf(keyA);
  assert.equal(guard.canSave(keyA, vA1), false, 'even new version must be blocked while mutation is still in flight');

  // (3) Other keys (and same key in another profile) remain unaffected during and after keyA mutation.
  assert.equal(guard.canSave(keyB, vB0), true, 'other key must not be blocked');
  assert.equal(guard.canSave(keyOtherProfile, vOther0), true, 'other profile must not be blocked');

  endMut();
  assert.equal(guard.canSave(keyA, vA0), false, 'stale editor from before mutation must stay blocked after mutation finishes');
  assert.equal(guard.canSave(keyA, vA1), true, 'fresh editor rendered after mutation can save again');
  assert.equal(guard.canSave(keyB, vB0), true);
});

test('sound: 曲 and 効果音 are under one type, and picking a sound saves it', () => {
  const prevDocument = globalThis.document;
  globalThis.document = { createElement: tag => new FakeEl(tag) };
  try {
    const drafts = [], saved = [];
    const rows = (action, isMacos = true, more = {}) => { const [kinds, nest] = actionBody(action, { isMacos, onChange: a => saved.push(a), onDraft: a => drafts.push(a), toast() {}, backend: {}, ...more }).children; return [kinds, ...nest.children]; };
    const press = (row, name) => row.children.find(b => (b.getAttribute('aria-label') ?? b.textContent) === name).listeners.get('click')();
    assert.deepEqual(rows(blankAction('music'))[0].children.map(b => b.textContent), ['曲', '効果音', '音量']);
    press(rows(blankAction('music'))[0], '効果音');
    assert.deepEqual(drafts.at(-1), { type: 'sound', id: '' });
    assert.equal(isComplete(drafts.at(-1)), false);
    press(rows({ type: 'sound', id: 'clap' }, false)[0], '曲');
    assert.equal(drafts.at(-1).service, 'spotify', 'Windows has no Apple Music');

    // A song starts at the service chosen last, and at Spotify before one was chosen.
    let last = null;
    const musicService = { get: () => last, set: id => { last = id; } };
    const song = (isMacos = true) => { press(rows({ type: 'sound', id: 'clap' }, isMacos, { musicService })[0], '曲'); return drafts.at(-1).service; };
    assert.equal(song(), 'spotify');
    press(rows({ ...blankAction('music'), service: 'spotify' }, true, { musicService })[2], 'Apple Music');
    assert.equal(drafts.at(-1).service, 'appleMusic');
    assert.equal(song(), 'appleMusic');
    assert.equal(song(false), 'spotify');
    last = 'gone';
    assert.equal(song(), 'spotify');

    const groups = rows(blankAction('sound'))[1].children;
    assert.deepEqual(groups.map(g => g.children.length), [2, 3, 5]);
    press(groups[2], 'クラップ+');
    assert.deepEqual(saved, [{ type: 'sound', id: 'clapPlus' }]);
    assert.equal(isComplete(saved[0]), true);
    assert.equal(actionText(saved[0]), 'クラップ+');
    assert.equal(actionText({ type: 'sound', id: 'ode' }), '♪ 歓喜の歌', 'as any song');

    // With 試聴 on, a sound is heard as it is chosen, and again when pressed again.
    const heard = [];
    let hears = true;
    const sound = { volume: () => 70, setVolume() {}, hears: () => hears, setHears: on => { hears = on; }, preview: id => heard.push(id) };
    const [, list, below] = rows({ type: 'sound', id: 'clap' }, true, { sound });
    const count = saved.length;
    press(list.children[2], 'クラップ');
    assert.deepEqual([heard, saved.length], [['clap'], count]);
    press(list.children[2], 'ドスン');
    assert.deepEqual([heard, saved.at(-1).id], [['clap', 'thud'], 'thud']);
    below.children[1].listeners.get('click')();
    press(list.children[2], 'シャッ');
    assert.deepEqual([heard.length, saved.at(-1).id], [2, 'shaker']);
    assert.ok(!availableStepTypes({}).some(t => t.id === 'sound'));
    assert.equal(typeChips('sound', () => {}, null).children[0].title, 'Music');
  } finally {
    globalThis.document = prevDocument;
  }
});

test('sound player: hits pile up, a roll starts over, a song stops, and the device is let go', async () => {
  const log = [], timers = [];
  const param = { setValueAtTime() {}, linearRampToValueAtTime() {}, value: 1 };
  const node = () => ({ gain: { ...param }, connect: to => to });
  const audio = {
    state: 'suspended', currentTime: 0, destination: {}, createGain: node,
    resume: async () => { audio.state = 'running'; log.push('resume'); },
    suspend: () => { audio.state = 'suspended'; log.push('suspend'); },
    decodeAudioData: async file => file,
    createBufferSource: () => ({ connect: to => to, start() { log.push(`start ${this.buffer}`); audio.last = this; }, stop() { log.push(`stop ${this.buffer}`); } }),
  };
  let loads = 0;
  const player = soundPlayer({ context: () => audio, load: async f => { loads += 1; return f; }, volume: () => 100, setTimer: f => timers.push(f), clearTimer: n => { if (n) timers[n - 1] = null; } });
  const took = () => log.splice(0);
  await player.play('clap');
  await player.play('clap');
  assert.deepEqual(took(), ['resume', 'start clap.wav', 'start clap.wav']);
  assert.equal(loads, 1);
  await player.play('drumroll');
  await player.play('drumroll');
  assert.deepEqual(took(), ['start drumroll.m4a', 'stop drumroll.m4a', 'start drumroll.m4a']);
  await player.play('ode');
  await player.play('wedding');
  assert.deepEqual(took(), ['start ode.m4a', 'stop ode.m4a', 'start wedding.m4a']);
  await player.play('wedding');
  assert.deepEqual(took(), ['stop wedding.m4a']);
  // While choosing, one at a time.
  player.silence();
  took();
  await player.preview('drumroll');
  await player.preview('ode');
  assert.deepEqual(took(), ['start drumroll.m4a', 'stop drumroll.m4a', 'start ode.m4a']);
  await player.preview('ode');
  assert.deepEqual(took(), ['stop ode.m4a']);
  // A click elsewhere ends what was only tried, not what a button plays.
  await player.play('drumroll');
  player.endPreview();
  assert.deepEqual(took(), ['start drumroll.m4a']);
  await player.preview('wedding');
  player.endPreview();
  assert.deepEqual(took(), ['stop drumroll.m4a', 'start wedding.m4a', 'stop wedding.m4a']);
  const slow = player.preview('ode');
  player.endPreview();
  await slow;
  assert.deepEqual(took(), []);
  // The same one by a button, before the one that was tried is loaded: it sounds once.
  const tried = player.preview('crash');
  player.endPreview();
  await Promise.all([tried, player.play('crash')]);
  assert.equal(took().filter(s => s.startsWith('start')).length, 1);
  // Pressed twice before it was loaded: it never starts.
  const again = soundPlayer({ context: () => audio, load: async f => f, volume: () => 100, setTimer: f => timers.push(f), clearTimer() {} });
  await Promise.all([again.play('ode'), again.play('ode')]);
  assert.deepEqual(took(), []);
  timers.filter(Boolean).at(-1)();
  assert.deepEqual(took(), ['suspend']);
  // The song asked for last plays, though the one before it is loaded later.
  const waits = { 'ode.m4a': 30, 'wedding.m4a': 1 };
  const late = () => soundPlayer({ context: () => audio, load: f => new Promise(done => { setTimeout(done, waits[f], f); }), volume: () => 100, setTimer() {}, clearTimer() {} });
  const two = late();
  await Promise.all([two.play('ode'), two.play('wedding')]);
  assert.deepEqual(took().filter(l => l !== 'resume'), ['start wedding.m4a']);
  // A button plays the song that is still loading to be tried.
  const chosen = late();
  await Promise.all([chosen.preview('ode'), chosen.play('ode')]);
  assert.deepEqual(took().filter(l => l !== 'resume'), ['start ode.m4a']);
  await assert.rejects(again.play('moo'));
  assert.deepEqual([undefined, 'x', -1, 101, 0, 30].map(readVolume), [50, 50, 50, 50, 0, 30]);
});

test('the empty steps of a macro that is pasted over the same one are marked at once', t => {
  const prevDocument = globalThis.document;
  globalThis.document = { createElement: tag => new FakeEl(tag) };
  t.after(() => { endFreshSteps(); globalThis.document = prevDocument; });
  const slot = 'fm1/btn.FX|press';
  const kept = [];
  const ctx = { slot, onChange: a => kept.push(a), onDraft: a => kept.push(a), toast() {}, backend: {}, recording: { get: () => null, set() {} } };
  const marks = macro => walk(actionBody(macro, ctx), e => hasClass(e, 'step')).map(e => hasClass(e, 'is-unset'));
  const body = actionBody({ type: 'sequence', steps: [{ type: 'text', text: 'a' }] }, ctx);
  walk(body, e => e.tag === 'button' && e.textContent?.includes('STEP')).at(-1).listeners.get('click')();
  let made = kept.at(-1);
  if (typeof made === 'function') made = made({ type: 'sequence', steps: [{ type: 'text', text: 'a' }] });
  assert.deepEqual(marks(made), [false, false]);
  assert.deepEqual(marks(structuredClone(made)), [false, false]); // drawn from the settings again
  markPasted('fm1/btn.CTL|press', made); // another button
  assert.deepEqual(marks(structuredClone(made)), [false, false]);
  markPasted(slot, structuredClone(made));
  assert.deepEqual(marks(structuredClone(made)), [false, true]);
});

test('an empty step counts as not set, one typed wrong or ready does not', async () => {
  const { isUnset } = await import('../src/js/actions-ui.js');
  for (const type of ['key', 'menu', 'text', 'open', 'url']) assert.equal(isUnset(blankAction(type)), true, type);
  assert.equal(isUnset({ type: 'mouse', at: 'point', x: null, y: null, button: 'left', clicks: 1 }), true);
  assert.equal(isUnset(blankAction('mouse')), false);
  assert.equal(isUnset(blankAction('wait')), false);
  assert.equal(isUnset({ type: 'key', key: 'KeyA', mods: [] }), false);
  assert.equal(isUnset({ type: 'url', url: 'example' }), false);
});

test('a field with something that cannot be saved says why under it, in a macro too', t => {
  const prevDocument = globalThis.document;
  globalThis.document = { createElement: tag => new FakeEl(tag) };
  t.after(() => { globalThis.document = prevDocument; });
  const noteOf = root => walk(root, e => hasClass(e, 'field-problem'))[0];
  const shows = note => !note.hidden && !hasClass(note, 'is-off');
  const ctx = { onChange() {}, onDraft() {}, toast() {}, backend: {}, recording: { get: () => null, set() {} } };
  const inMacro = step => actionBody({ type: 'sequence', steps: [step] }, ctx);
  const draw = step => [actionBody(step, ctx), inMacro(step)];

  for (const body of draw({ type: 'url', url: 'example' })) {
    const note = noteOf(body);
    const input = walk(body, e => e.tag === 'input' && hasClass(e, 'path'))[0];
    assert.equal(walk(note, e => hasClass(e, 'caution-text'))[0].textContent, 'URLが正しくありません');
    assert.ok(shows(note));
    input.value = 'example.';
    input.listeners.get('input')();
    assert.equal(shows(note), false); // gone at the first key, its place kept
    assert.equal(note.hidden, false);
    input.value = 'example';
    input.listeners.get('blur')();
    assert.ok(shows(note)); // back to what it was: no change event tells of it
  }
  for (const url of ['', 'https://example.com']) for (const body of draw({ type: 'url', url })) assert.equal(noteOf(body).hidden, true);

  const lineOf = note => walk(note, e => hasClass(e, 'caution-text'))[0].textContent;
  for (const folder of [false, true]) for (const body of draw({ type: 'open', target: '', ...(folder ? { folder } : {}) })) {
    const note = noteOf(body);
    const input = walk(body, e => e.tag === 'input' && hasClass(e, 'path'))[0];
    assert.equal(note.hidden, true);
    input.value = 'Applications/Safari.app';
    input.listeners.get('blur')();
    assert.ok(shows(note));
    assert.equal(lineOf(note), '場所は絶対パスで指定してください');
    input.value = '/';
    input.listeners.get('input')();
    assert.equal(shows(note), false);
    input.value = `/${'a'.repeat(5000)}`;
    input.listeners.get('blur')();
    assert.match(lineOf(note), /文字までです$/);
    input.value = '/Applications/Safari.app';
    input.listeners.get('blur')();
    assert.equal(shows(note), false);
  }

  for (const body of draw({ type: 'text', text: 'あ'.repeat(100) })) {
    const note = noteOf(body);
    const area = walk(body, e => e.tag === 'textarea')[0];
    assert.equal(shows(note), false);
    area.value += 'い';
    area.listeners.get('input')();
    assert.ok(shows(note));
    assert.equal(walk(note, e => hasClass(e, 'caution-text'))[0].textContent, '100文字以内で入力してください');
    area.value = 'あ';
    area.listeners.get('input')();
    assert.equal(shows(note), false);
  }
});

test('`~/…` typed for a path is put right, as the settings file would read it', () => {
  assert.equal(fromHome('~/絵/a b.clip', '/Users/me'), '/Users/me/絵/a b.clip');
  assert.equal(fromHome('~', '/Users/me'), '/Users/me');
  assert.equal(fromHome('~\\絵\\a.clip', '/Users/me/'), '/Users/me/絵/a.clip');
  assert.equal(fromHome('~/a\\b', '/Users/me'), '/Users/me/a\\b');
  assert.equal(fromHome('~/絵/a.clip', 'C:\\Users\\me'), 'C:\\Users\\me\\絵\\a.clip');
  for (const other of ['~you/a', '/a/~/b', 'a.clip', '', `~/${'a'.repeat(1024)}`]) assert.equal(fromHome(other, '/Users/me'), null, other);
  assert.equal(fromHome('~/a', null), null, 'the home folder is not known');
});
