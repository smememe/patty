// The mode for moving the pieces of the tutorial by hand. Added by serve.py; not in the app.
import { BYE, HELLO, tutorialSteps } from '/js/tutorial.js';
import { OFFSETS } from '/js/tutorial-layout.js';

const NAMES = { hello: 'ありがとう', connect: 'つないで', permission: '許可', profile: 'アプリごと', color: 'カラーと音楽', bye: "Let's Patty" };
const ids = ['hello', ...tutorialSteps({ needsPermission: true }).map(s => s.id), 'bye'];
const at = Math.max(0, ids.indexOf(new URLSearchParams(location.search).get('step')));
const HOLD = 1e9;
HELLO.ms = at === 0 ? HOLD : 0;
BYE.ms = HOLD;

const pause = ms => new Promise(resolve => { setTimeout(resolve, ms); });
const css = `
  .tutorial-hello { animation: none !important; }
  [data-piece] { cursor: grab; user-select: none; touch-action: none; }
  [data-piece]:hover { outline: 2px dashed #4a8cff; outline-offset: 4px; }
  [data-piece].adj-on { outline: 2px solid #4a8cff; outline-offset: 4px; }
  #adj { position: fixed; z-index: 99; right: 12px; bottom: 12px; display: grid; gap: 8px; width: 216px; padding: 12px; border-radius: 10px; background: #26262b; color: #fff; font: 12px/18px system-ui; }
  #adj div { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  #adj button { height: 28px; padding: 0 6px; border: 0; border-radius: 6px; background: #47474f; color: #fff; font: inherit; cursor: pointer; }
  #adj button:hover { background: #5b5b65; }
  #adj button.on { background: #4a8cff; }
  #adj output { font-variant-numeric: tabular-nums; }
  #adj small { color: #b9b9c2; font-size: 11px; line-height: 16px; }
  #adj.bad output { color: #ff9b8f; }`;

let picked = null;
const undo = [];
const place = piece => { const [x, y, turn = 0, percent = 100] = OFFSETS[piece] ?? [0, 0]; return [x, y, turn, percent]; };
const nodeOf = piece => document.querySelector(`[data-piece="${piece}"]`);
/** The character and the speech of the same line. */
const pair = piece => (/\.(art|bubble)$/.test(piece) ? ['art', 'bubble'].map(k => piece.replace(/(art|bubble)$/, k)) : [piece]);

const panel = document.createElement('div');
panel.id = 'adj';
panel.innerHTML = `<div>${ids.map((id, i) => `<button type="button" data-step="${id}" class="${i === at ? 'on' : ''}">${NAMES[id]}</button>`).join('')}</div>
  <output>絵か吹き出しをドラッグ</output>
  <div><button type="button" data-do="left">↺ 左へ1°</button><button type="button" data-do="right">↻ 右へ1°</button><button type="button" data-do="smaller">− 小さく</button><button type="button" data-do="larger">+ 大きく</button><button type="button" data-do="undo">1つ戻す</button><button type="button" data-do="reset">元の位置</button></div>
  <small>矢印キー: 1px (Shiftで10px)<br>Shift+ドラッグ: 絵と吹き出しを一緒に<br>角度・大きさ: Shift+クリックで5倍</small>`;
const say = (text, bad = false) => { panel.querySelector('output').textContent = text; panel.classList.toggle('bad', bad); };
const signed = v => (v > 0 ? `+${v}` : `${v}`);
const report = done => {
  if (!picked) return;
  const [x, y, turn, percent] = place(picked);
  say(`${picked.endsWith('.bubble') ? '吹き出し' : '絵'}  右 ${signed(x)}  下 ${signed(y)}  角度 ${signed(turn)}°  ${percent}%${done ? '  保存した' : ''}`);
};

/** The places are kept as in the lowest window; the tutorial shows them larger where there is room. */
const size = () => Number(document.querySelector('#tutorial').style.getPropertyValue('--size')) || 1;
const move = (piece, [x, y, turn, percent]) => {
  OFFSETS[piece] = [Math.round(x), Math.round(y), turn, percent];
  const node = nodeOf(piece);
  if (!node) return;
  node.style.translate = `calc(${OFFSETS[piece][0]}px * var(--size)) calc(${OFFSETS[piece][1]}px * var(--size))`;
  node.style.setProperty('--turn', `${turn}deg`);
  node.style.scale = percent / 100;
};
const pick = piece => {
  picked = piece;
  for (const n of document.querySelectorAll('.adj-on')) n.classList.remove('adj-on');
  nodeOf(piece)?.classList.add('adj-on');
};

// One at a time, so that an older place never lands on a newer one.
let saving = Promise.resolve();
const save = () => {
  saving = saving.then(async () => {
    const r = await fetch('/__layout', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(OFFSETS) });
    if (!r.ok) throw new Error(await r.text());
    // The tutorial places it anew, as it will do in the app.
    dispatchEvent(new Event('resize'));
    report(true);
  }).catch(e => say(`保存できない: ${e.message}`, true));
  return saving;
};
const change = to => {
  undo.push(Object.fromEntries(Object.keys(to).map(p => [p, place(p)])));
  for (const [p, v] of Object.entries(to)) move(p, v);
  save();
};

let drag = null;
addEventListener('pointerdown', e => {
  const piece = e.target.closest?.('[data-piece]')?.dataset.piece;
  if (!piece || e.button !== 0) return;
  e.preventDefault();
  pick(piece);
  report(false);
  drag = { x: e.clientX, y: e.clientY, from: Object.fromEntries((e.shiftKey ? pair(piece) : [piece]).map(p => [p, place(p)])) };
}, true);
addEventListener('pointermove', e => {
  if (!drag) return;
  for (const [p, [x, y, ...rest]] of Object.entries(drag.from)) move(p, [x + (e.clientX - drag.x) / size(), y + (e.clientY - drag.y) / size(), ...rest]);
  report(false);
}, true);
const drop = () => {
  if (!drag) return;
  const { from } = drag;
  drag = null;
  if (Object.entries(from).every(([p, v]) => place(p).join() === v.join())) return;
  undo.push(from);
  save();
};
addEventListener('pointerup', drop, true);
addEventListener('pointercancel', drop, true);

const stepBack = () => {
  const from = undo.pop();
  if (!from) return;
  for (const [p, v] of Object.entries(from)) move(p, v);
  pick(Object.keys(from)[0]);
  save();
};
const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
addEventListener('keydown', e => {
  if ((e.metaKey || e.ctrlKey) && e.key === 'z') stepBack();
  else if (picked && ARROWS[e.key]) {
    const [x, y, ...rest] = place(picked), n = e.shiftKey ? 10 : 1;
    change({ [picked]: [x + ARROWS[e.key][0] * n, y + ARROWS[e.key][1] * n, ...rest] });
  } else return;
  e.preventDefault();
  e.stopImmediatePropagation();
}, true);

// The steps are changed with the panel: a click after a drag must not go on.
addEventListener('click', async e => {
  if (!e.isTrusted) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  const b = e.target.closest?.('#adj button');
  if (!b) return;
  if (b.dataset.do === 'undo') stepBack();
  else if (b.dataset.do === 'reset') {
    if (picked) change({ [picked]: [0, 0, 0, 100] });
  } else if (b.dataset.do) {
    if (!picked) return;
    const [x, y, turn, percent] = place(picked), n = e.shiftKey ? 5 : 1;
    const [turned, grown] = { left: [-n, 0], right: [n, 0], smaller: [0, -2 * n], larger: [0, 2 * n] }[b.dataset.do];
    change({ [picked]: [x, y, turn + turned, Math.max(20, Math.min(percent + grown, 400))] });
  } else {
    await saving;
    location.search = `?untrusted&tutorial&step=${b.dataset.step}`;
  }
}, true);

addEventListener('DOMContentLoaded', async () => {
  const style = document.createElement('style');
  style.textContent = css;
  document.head.append(style);
  // `&view`: without the panel, for pictures.
  if (!new URLSearchParams(location.search).has('view')) document.body.append(panel);
  if (at === 0) return;
  while (!document.querySelector('#tutorial-talk [data-piece]')) await pause(50);
  // One at a time: the next click counts only when the step has changed.
  for (let i = 1; i < at; i++) {
    document.querySelector('.tutorial-next').click();
    while (!document.querySelectorAll('.tutorial-dots span')[i]?.classList.contains('on')) await pause(20);
  }
});
