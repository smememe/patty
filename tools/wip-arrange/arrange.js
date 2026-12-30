// The bar of the arranging page: puts in a sample picture, and sends where everything lies to serve.py.
import { WIP_BORDER, WIP_SHAPES } from './js/wip.js';
import { wipDay, wipTextBox } from './js/wip-parts.js';
import { WIP_TASTES } from './js/wip-tastes.js';

const STORE = 'wip-parts-v2';
const $ = id => document.getElementById(id);
const wait = ms => new Promise(done => setTimeout(done, ms));
const round = v => Math.round(v * 10000) / 10000;
const chosen = () => document.querySelector('#frames [aria-checked="true"]').dataset.taste;

/** From the middle to the nearest side or corner: [side, how far from there]. */
function anchored(v, half) {
  const side = Math.abs(v) > 0.17 ? Math.sign(v) : 0;
  return [side, round(side ? half - Math.abs(v) : v)];
}
/** The place in one shape. `w` is the width of a text for a size of 1; a stamp has none and goes by its middle. */
function place({ x, y, size, angle }, shape, w) {
  const side = Math.abs(x) > 0.1 ? Math.sign(x) : 0;
  const half = w === null ? 0 : side * w * size / 2;
  const turn = angle * Math.PI / 180;
  const endX = x + half * Math.cos(turn);
  const [ax, dx] = w === null ? anchored(x, shape.w / 2) : [side, round(side ? shape.w / 2 - side * endX : endX)];
  const [ay, dy] = anchored(y + half * Math.sin(turn), shape.h / 2);
  return { at: [ax, ay], inset: [dx, dy], size: round(size), ...(angle && { angle: round(angle) }) };
}
/** The name of a color that changes with the tone. */
function named({ color, light, ownColor }, taste) {
  const looks = taste.tones ?? [];
  if (looks.some(t => t.light === color) || (light && !ownColor)) return 'light';
  return looks.some(t => t.ink === color) ? 'ink' : color;
}
// A date that was written anew is a plain text to the page, but still the day here.
function row(part, taste) {
  const account = part.id === 'account';
  // The account name is stored without its text; it is measured with the one on the screen.
  const w = part.stamp ? null : wipTextBox(document.createElement('canvas').getContext('2d'), account ? { ...part, text: '@account' } : part).w;
  const { square, tall, wide } = Object.fromEntries(WIP_SHAPES.map(s => [s.id, place(part.spots[s.id], s, w)]));
  const differs = p => JSON.stringify(p) !== JSON.stringify(square);
  return {
    ...(part.stamp ? { stamp: part.stamp } : account ? { what: 'account' } : part.day || part.text.trim() === wipDay(new Date()) ? { what: 'day' } : { text: part.text }),
    ...(!part.stamp && { font: part.font, color: named(part, taste) }),
    ...square, ...(differs(tall) && { tall }), ...(differs(wide) && { wide }),
  };
}

async function save() {
  // Stores what lies there now, without waiting.
  window.dispatchEvent(new Event('pagehide'));
  const taste = WIP_TASTES.find(t => t.id === chosen());
  const parts = JSON.parse(localStorage.getItem(`${STORE}-${taste.id}`));
  const answer = await fetch('/__layout', {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ taste: taste.id, rows: parts.map(p => row(p, taste)) }),
  });
  if (!answer.ok) throw new Error(await answer.text());
}

// In place of the button that saves the image.
$('save').style.display = 'none';
const button = (text, look, run) => {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = look;
  b.textContent = text;
  b.addEventListener('click', () => run(b));
  $('tools').append(b);
};
button('戻す', 'chip-filter', () => { location.href = '/?arrange&reset'; });
button('決める', 'btn-filled', async b => {
  try {
    await save();
    b.textContent = '決めた';
  } catch (e) {
    console.error(e);
    b.textContent = e.message;
    await wait(2500);
  }
  await wait(1500);
  b.textContent = '決める';
});

// A sample picture, as nothing can be moved without one. Another can be dropped on it.
while ($('stamp-list').querySelector('button')?.disabled !== false) await wait(100);
document.querySelector('[data-taste="cool"]').click();
const c = document.createElement('canvas');
c.width = c.height = 1200;
const ctx = c.getContext('2d');
ctx.fillStyle = '#A9C0CF';
ctx.fillRect(0, 0, 1200, 1200);
ctx.fillStyle = '#FFFFFF';
ctx.fillRect(1200 * WIP_BORDER * 4, 1200 * WIP_BORDER * 4, 1200 * (1 - WIP_BORDER * 8), 1200 * (1 - WIP_BORDER * 8));
const files = new DataTransfer();
files.items.add(new File([await new Promise(done => c.toBlob(done))], 'sample.png', { type: 'image/png' }));
$('file').files = files.files;
$('file').dispatchEvent(new Event('change', { bubbles: true }));
