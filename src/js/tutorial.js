// The tutorial shown the first time the app is opened: a hello, dialogs, then parts of the real screen in a frame.

import { OFFSETS } from './tutorial-layout.js';

const GAP = 14, MARGIN = 12;
const ARROW = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M3 9.5h9V4.5L21 12l-9 7.5v-5H3z"/></svg>';

/**
 * The drawings, three times as large as they are shown (the first and the last one twice): they are shown larger where there is room. The two characters keep the sizes they have in the original picture:
 * all of them are shown at a fifth of it, except the first and the last one, which have the screen to themselves.
 */
const ART = {
  welcome: { src: 'tutorial/01_welcome_all.png', w: 467, h: 391, alt: 'Welcome to Patty',
    confetti: { src: 'tutorial/confetti_welcome.png', size: 55, at: [[57, 66], [80, 110], [370, 118], [118, 128], [421, 134], [27, 142], [365, 176], [411, 201], [438, 241], [80, 298]] } },
  cable: { src: 'tutorial/02_buns_cable.png', w: 172, h: 186 },
  pickleAway: { src: 'tutorial/16_pickle_c.png', w: 107, h: 104 },
  pickleFront: { src: 'tutorial/03_pickle_a.png', w: 107, h: 104 },
  hand: { src: 'tutorial/06_buns_hand.png', w: 174, h: 186 },
  question: { src: 'tutorial/07_pickle_question.png', w: 136, h: 114 },
  music: { src: 'tutorial/08_buns_color_music.png', w: 225, h: 195 },
  letsPatty: { src: 'tutorial/09_letspatty_all.png', w: 526, h: 300, alt: "Let's Patty",
    confetti: { src: 'tutorial/confetti_letspatty.png', size: 65, at: [[351, 27], [149, 29], [91, 67], [500, 89], [422, 91], [30, 124], [85, 184], [455, 193], [50, 231], [436, 273]] } },
};

/** Shown for a moment, first and last; they go away by themselves. */
// The words are in the drawings themselves, so there is no speech bubble.
// Each goes together with the last of its confetti.
// `rest`: the empty moment after it, before the first step.
export const HELLO = { id: 'hello', art: ART.welcome, ms: 1000, rest: 350 };
export const BYE = { id: 'bye', art: ART.letsPatty, ms: 1000 };
/** The longest wait for something to fade out; a slow computer may start the fade late. */
const LEAVE_MAX_MS = 1500;
/** From one step to the next: what is said and the frames, not the dimming or the buttons. */
const STEP_OUT_MS = 100, STEP_IN_MS = 200;
/** The first step comes in softly, with the buttons. */
const FIRST_IN_MS = 600;

const ended = animations => new Promise(resolve => {
  const timer = setTimeout(resolve, LEAVE_MAX_MS);
  Promise.allSettled(animations.map(a => a.finished)).then(() => { clearTimeout(timer); resolve(); });
});

/**
 * The steps in order. `spots` names the parts of the screen in the frame (the first one is where the speech goes);
 * without it the step is a dialog. `lines`: one sentence each, said in turn.
 * `bubble`: its size; the drawing is made for that size by tools/make_bubbles.py.
 */
export function tutorialSteps({ needsPermission }) {
  return [
    { id: 'connect', lines: [
      { who: 'バンズくん', art: ART.cable, bubble: [272, 137], text: 'デバイスを持っている人は\nケーブルで早速つないで!' },
      { who: 'ピクルス', art: ART.pickleFront, bubble: [256, 128], text: '持ってない人も\nPattyの機能を試せる…' },
    ] },
    ...(needsPermission ? [{ id: 'permission', permission: true, lines: [
      { who: 'バンズくん', art: ART.hand, bubble: [260, 131], text: 'アクションを送るには\nMacの許可が必要なんだ' },
      { who: 'ピクルス', art: ART.question, bubble: [292, 166], icon: 'Patty', text: '『アクセシビリティ』で\nPattyをオンにしてくれる?' },
    ] }] : []),
    { id: 'profile', spots: ['profile'], lines: [{ who: 'ピクルス', art: ART.pickleAway, bubble: [228, 114], text: 'アプリケーションごとに\n設定を決められる…' }] },
    { id: 'color', spots: ['colors', 'music'], lines: [{ who: 'バンズくん', art: ART.music, bubble: [272, 137], text: 'デバイスカラーの変更も、\n好きな音楽も!!' }] },
  ];
}

const overlaps = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const clamp = (v, low, high) => Math.max(low, Math.min(v, high));

/** Where the character and the speech go: to the right of the first hole if they fit, inside the window, and off every hole where there is room. */
export function placeCard(holes, card, area) {
  const [t] = holes;
  const xs = [t.x + t.w / 2 - card.w / 2, t.x, t.x + t.w - card.w];
  const ys = [t.y, t.y + t.h / 2 - card.h / 2, t.y + t.h - card.h];
  const spots = [
    ...ys.map(y => ({ x: t.x + t.w + GAP, y })),
    ...xs.map(x => ({ x, y: t.y + t.h + GAP })),
    ...xs.map(x => ({ x, y: t.y - GAP - card.h })),
    ...ys.map(y => ({ x: t.x - GAP - card.w, y })),
  ].map(p => ({
    x: clamp(p.x, MARGIN, Math.max(MARGIN, area.w - MARGIN - card.w)),
    y: clamp(p.y, MARGIN, Math.max(MARGIN, area.h - MARGIN - card.h)),
  }));
  return spots.find(p => !holes.some(h => overlaps({ ...p, w: card.w, h: card.h }, h))) ?? spots[0];
}

/** Whether a drawing or a bubble lies over a hole. They are round: the corners of their boxes are empty. */
const covers = (piece, hole) => {
  const rx = piece.w / 2, ry = piece.h / 2, x = piece.x + rx, y = piece.y + ry;
  return Math.hypot((clamp(x, hole.x, hole.x + hole.w) - x) / rx, (clamp(y, hole.y, hole.y + hole.h) - y) / ry) < 1;
};

/**
 * Where the pieces go that were moved by hand. `box` is what they take up, measured from the automatic place to the right
 * of the first hole; that place is always the start, so that they stay with what they point at when the screen changes.
 * `parts`: the pieces themselves inside of `box`; what is empty between them and at their corners may lie over a hole.
 */
export function placeMoved(holes, box, area, parts = [{ x: 0, y: 0, w: box.w, h: box.h }]) {
  const [t] = holes;
  const p = {
    x: clamp(t.x + t.w + GAP + box.x, MARGIN, Math.max(MARGIN, area.w - MARGIN - box.w)),
    y: clamp(Math.max(MARGIN, t.y) + box.y, MARGIN, Math.max(MARGIN, area.h - MARGIN - box.h)),
  };
  return holes.some(h => parts.some(s => covers({ ...s, x: p.x + s.x, y: p.y + s.y }, h))) ? placeCard(holes, box, area) : p;
}

/** How large the characters and the speech are: as drawn in the lowest window, larger where there is room. */
export const sizeIn = height => clamp(1 + (height - 600) * .0015, 1, 1.3);

const div = (className, text = '') => {
  const d = document.createElement('div');
  d.className = className;
  d.textContent = text;
  return d;
};

/** What is said. `icon`: the name that stands out, with the app's icon in front of it as in the list of the system settings. */
const words = ({ text, icon }) => {
  const d = div('tutorial-text', text);
  if (!icon) return d;
  const img = document.createElement('img');
  img.src = 'app-icon.png';
  img.alt = '';
  const name = document.createElement('span');
  name.className = 'tutorial-name';
  name.append(img, icon);
  const rest = d.firstChild.splitText(text.indexOf(icon));
  rest.data = rest.data.slice(icon.length);
  rest.before(name);
  return d;
};

/** Moves a piece from its automatic place, turns it and makes it larger or smaller, by what was set for it. */
const put = (node, piece) => {
  const [x, y, turn = 0, percent = 100] = OFFSETS[piece] ?? [0, 0];
  node.dataset.piece = piece;
  node.style.translate = `calc(${x}px * var(--size)) calc(${y}px * var(--size))`;
  // A speech bubble turns without its words.
  node.style.setProperty('--turn', `${turn}deg`);
  node.style.scale = percent / 100;
  return node;
};

const character = ({ who, art }) => {
  const img = document.createElement('img');
  img.className = 'tutorial-art';
  img.src = art.src;
  img.style.setProperty('--w', art.w);
  img.style.setProperty('--h', art.h);
  img.alt = art.alt ?? who;
  if (!art.confetti) return img;
  // The confetti flies out from behind the drawing, once, and is gone a little outside of where it was drawn.
  const { src, size, at } = art.confetti;
  const all = document.createElement('div');
  all.className = 'tutorial-burst';
  all.append(...at.map(([x, y], i) => {
    const piece = document.createElement('i');
    const set = { '--x': x - art.w / 2, '--y': y - art.h / 2, '--i': i, '--side': size, '--spin': `${i % 2 ? 70 : -70}deg` };
    for (const [name, value] of Object.entries(set)) piece.style.setProperty(name, value);
    piece.style.backgroundImage = `url(${src})`;
    return piece;
  }), img);
  return all;
};

/**
 * Runs the tutorial in `root`. The page behind cannot be touched: the frames only show it.
 * - `spot(name)`: { el, pad, radius } of a part of the screen, or null when it is not there
 * - `enter(id)` / `leave(id)`: get the screen ready for a step, and put it back
 * - `permission`: { granted(), ask() }
 * - `done({ skipped, seen })`: it was closed; `seen` has the ids of the steps that were shown
 */
export function startTutorial(root, { steps, spot, enter = () => {}, leave = () => {}, permission, done }) {
  const $ = sel => root.querySelector(sel);
  const hello = $('.tutorial-hello'), talk = $('.tutorial-talk'), next = $('.tutorial-next'),
    skip = $('.tutorial-skip'), bar = $('.tutorial-bar'), dots = $('.tutorial-dots'), allow = $('.tutorial-allow'), shade = $('.tutorial-shade');
  const listeners = new AbortController();
  const on = (target, type, fn, capture = false) => target.addEventListener(type, fn, { signal: listeners.signal, capture });
  const seen = new Set();
  let at = 0;
  next.innerHTML = `Next ${ARROW}`;

  const resize = () => root.style.setProperty('--size', sizeIn(root.getBoundingClientRect().height));

  const place = () => {
    resize();
    const area = root.getBoundingClientRect();
    const holes = (steps[at].spots ?? []).map(spot).filter(Boolean).map(({ el, pad = 4, radius = 8 }) => {
      const r = el.getBoundingClientRect();
      return { x: r.x - area.x - pad, y: r.y - area.y - pad, w: r.width + pad * 2, h: r.height + pad * 2, radius: radius + pad };
    });
    root.classList.toggle('has-spots', holes.length > 0);
    talk.style.left = talk.style.top = talk.style.translate = '';
    shade.replaceChildren();
    if (!holes.length) {
      // In a low window what was moved would be cut off at the top, or be under the buttons.
      const ends = () => {
        const all = [...talk.querySelectorAll('[data-piece]')].map(n => n.getBoundingClientRect());
        return { top: Math.min(...all.map(r => r.top)), bottom: Math.max(...all.map(r => r.bottom)) };
      };
      const top = area.y + MARGIN, bottom = bar.getBoundingClientRect().top - MARGIN;
      const wanted = ends(), much = (wanted.bottom - wanted.top) / (bottom - top);
      if (much > 1) root.style.setProperty('--size', sizeIn(area.height) / much);
      const now = ends();
      const by = Math.max(top - now.top, Math.min(0, bottom - now.bottom));
      if (by) talk.style.translate = `0 ${by}px`;
      return;
    }
    const add = (parent, name, attrs) => {
      const n = document.createElementNS('http://www.w3.org/2000/svg', name);
      for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
      parent.append(n);
      return n;
    };
    const box = h => ({ x: h.x, y: h.y, width: h.w, height: h.h, rx: h.radius });
    const mask = add(shade, 'mask', { id: 'tutorial-holes', maskUnits: 'userSpaceOnUse', x: 0, y: 0, width: area.width, height: area.height });
    add(mask, 'rect', { width: area.width, height: area.height, fill: '#fff' });
    for (const h of holes) add(mask, 'rect', { ...box(h), class: 'tutorial-hole', fill: '#000' });
    add(shade, 'rect', { class: 'tutorial-dim', width: area.width, height: area.height, mask: 'url(#tutorial-holes)' });
    for (const h of holes) add(shade, 'rect', { ...box(h), class: 'tutorial-frame' });
    const b = bar.getBoundingClientRect();
    const controls = { x: b.x - area.x, y: b.y - area.y, w: b.width, h: b.height };
    const from = talk.getBoundingClientRect();
    const pieces = [...talk.querySelectorAll('[data-piece]')].map(n => n.getBoundingClientRect());
    const left = Math.min(...pieces.map(r => r.left)), top = Math.min(...pieces.map(r => r.top));
    const taken = { x: left - from.x, y: top - from.y, w: Math.max(...pieces.map(r => r.right)) - left, h: Math.max(...pieces.map(r => r.bottom)) - top };
    const parts = pieces.map(r => ({ x: r.left - left, y: r.top - top, w: r.width, h: r.height }));
    const p = placeMoved([...holes, controls], taken, { w: area.width, h: area.height }, parts);
    talk.style.left = `${p.x - taken.x}px`;
    talk.style.top = `${p.y - taken.y}px`;
  };

  const showPermission = () => {
    const wanted = Boolean(steps[at].permission);
    const granted = wanted && permission.granted();
    allow.hidden = !wanted;
    allow.disabled = granted;
    allow.textContent = granted ? '許可されました' : 'システム設定を開く';
  };

  const show = () => {
    const s = steps[at];
    seen.add(s.id);
    enter(s.id);
    // ピクルス always stands on the right, and looks to the left.
    talk.replaceChildren(...s.lines.map((line, i) => {
      const row = div(line.who === 'ピクルス' ? 'tutorial-line on-right' : 'tutorial-line'), bubble = div('tutorial-bubble');
      bubble.style.setProperty('--w', line.bubble[0]);
      bubble.style.setProperty('--h', line.bubble[1]);
      bubble.style.setProperty('--drawing', `url(tutorial/bubble_${s.id}_${i}.svg)`);
      bubble.append(words(line));
      row.append(put(character(line), `${s.id}.${i}.art`), put(bubble, `${s.id}.${i}.bubble`));
      return row;
    }));
    // The button belongs to the last thing said.
    talk.lastElementChild.lastElementChild.append(allow);
    dots.setAttribute('aria-label', `${steps.length}ステップ中${at + 1}`);
    dots.replaceChildren(...steps.map((_, i) => {
      const d = document.createElement('span');
      d.classList.toggle('on', i === at);
      return d;
    }));
    showPermission();
    place();
  };

  const close = skipped => {
    listeners.abort();
    shade.replaceChildren();
    root.hidden = true;
    done({ skipped, seen });
  };

  const fade = (opacity, duration, { fill = 'none', easing = 'ease-out', also = [] } = {}) => [talk, ...also, ...shade.querySelectorAll('.tutorial-hole, .tutorial-frame')]
    .map(n => n.animate({ opacity }, { duration, easing, fill }));

  let moving = false;
  const goOn = async () => {
    // A double click is one step.
    if (moving) return;
    moving = true;
    // From what is seen now: it may still be coming in.
    const out = fade(0, STEP_OUT_MS, { fill: 'forwards' });
    await ended(out);
    moving = false;
    out.forEach(a => a.cancel());
    // Skipped meanwhile.
    if (root.hidden) return;
    leave(steps[at].id);
    if (at === steps.length - 1) { splash(BYE, () => close(false)); return; }
    // Allowed in the meantime: nothing to ask for.
    if (steps[at + 1].permission && permission.granted()) steps = steps.filter((_, i) => i !== at + 1);
    at += 1;
    show();
    fade([0, 1], STEP_IN_MS);
  };

  const begin = () => {
    talk.hidden = bar.hidden = false;
    show();
    fade([0, 1], FIRST_IN_MS, { easing: 'ease-in-out', also: [bar] });
  };

  let endSplash = () => {};
  const splash = ({ id, art, ms, rest = 0 }, then) => {
    hello.querySelector('.tutorial-burst, .tutorial-art').replaceWith(put(character({ art }), id));
    hello.classList.remove('is-leaving');
    talk.hidden = bar.hidden = true;
    hello.hidden = false;
    root.classList.remove('has-spots');
    shade.replaceChildren();
    root.focus({ preventScroll: true });
    endSplash = () => {
      clearTimeout(timer);
      if (hello.classList.contains('is-leaving')) return;
      hello.classList.add('is-leaving');
      const over = () => { hello.hidden = true; then(); };
      // Not hidden while it rests, only not seen: clicks and keys do nothing until the step is there.
      ended(hello.getAnimations()).then(() => { if (rest) setTimeout(over, rest); else over(); });
    };
    const timer = setTimeout(endSplash, ms);
  };

  on(root, 'click', e => {
    // The page closes its menus at a click outside them; the one in the frame stays.
    e.stopPropagation();
    // Buttons first: the click that starts the last splash must not end it.
    if (e.target.closest('button')) return;
    // Only a splash goes away at a click anywhere. The steps go on with Next alone: what is in a frame gets clicked to try it.
    if (!hello.hidden) endSplash();
  });
  // Keeps the keyboard on the card, and the page's own shortcuts away.
  on(root, 'mousedown', e => { if (!e.target.closest('button')) e.preventDefault(); });
  on(root, 'keydown', e => {
    e.stopPropagation();
    // Held down it would press Next again and again.
    if (e.key === 'Enter' && e.repeat) { e.preventDefault(); return; }
    // The keyboard is on the whole of it, not on Next: no focus ring before a key is used.
    if (e.key !== 'Enter' || e.target !== root) return;
    if (hello.hidden) goOn(); else endSplash();
  });
  // Tabbed past the last button the keyboard is on nothing, and the page would take the key.
  on(window, 'keydown', e => {
    if (e.target !== root.ownerDocument.body) return;
    e.stopPropagation();
    root.focus({ preventScroll: true });
  }, true);
  on(next, 'click', goOn);
  on(skip, 'click', () => { leave(steps[at].id); close(true); });
  on(allow, 'click', () => permission.ask());
  on(window, 'resize', () => { if (hello.hidden) place(); else resize(); });

  root.hidden = false;
  resize();
  splash(HELLO, begin);
  const inStep = () => hello.hidden && !root.hidden;
  return {
    permissionChanged: () => { if (inStep()) showPermission(); },
    /** The page behind was drawn again: another device can be there now. While it fades out, the next step is measured anyway. */
    redrawn: () => { if (inStep() && !moving) { enter(steps[at].id); place(); } },
  };
}
