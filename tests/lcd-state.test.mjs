import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { addPicture, choose, DEFAULTS, readSettings, removePicture, rgb565, screen, wantsSong } from '../src/js/lcd-state.js';
import { knob } from '../src/js/lcd-draw.js';

const at = (d, h, m, s = 0) => new Date(2026, 11, d, h, m, s).getTime();
const with_ = change => ({ ...DEFAULTS, ...change });

test('the place of the cover stays without one', () => {
  const s = with_({ main: 'jacket', foot: 'clock' }), now = at(20, 10, 0);
  assert.deepEqual([screen(s, now, { cover: {} }).main, screen(s, now, { cover: {} }).foot], ['jacket', 'clock']);
  assert.deepEqual([screen(s, now).main, screen(s, now).foot], ['jacket', 'clock']);
  assert.equal(readSettings({ main: 'jacket' }).main, 'jacket');
});

test('the strips stay over a picture on the whole screen, and can name the song', () => {
  const now = at(20, 10, 0), cover = {}, of = (s, song) => screen(with_(s), now, { cover, song });
  const small = of({ main: 'jacket', top: 'song', foot: 'song' }, 'A曲');
  assert.deepEqual([small.profile.name, small.profile.plain, small.foot, small.below.mark], ['A曲', true, 'song', 'music']);
  const none = of({ main: 'jacket', top: 'song', foot: 'song' });
  assert.deepEqual([none.profile.name, none.profile.mark, none.foot, none.below.name, none.below.mark], ['', 'music', 'song', '', 'music'], 'the strips stay with the note alone while nothing plays');
  const full = of({ main: 'jacket', top: 'date', foot: 'clock', full: true });
  assert.deepEqual([full.main, full.full, full.profile.name, full.foot], ['jacket', true, '12月20日 (日)  10:00', 'clock']);
  assert.equal(wantsSong(with_({ main: 'clock', top: 'song' })), true);
  assert.equal(wantsSong(with_({ main: 'clock' })), false);
});

test('off shows nothing', () => {
  assert.deepEqual(screen(with_({ main: 'clock', light: 'off' }), at(20, 15, 0)), {});
});

test('the strip above shows the app or the date and the time', () => {
  const now = at(20, 15, 5), profile = { name: 'CLIP STUDIO PAINT', image: null }, named = with_({ top: 'profile' });
  assert.deepEqual(screen(named, now, { profile }).profile, { ...profile, plain: false });
  assert.equal(screen(named, now, { profile: { name: '計算機' } }).profile.plain, true);
  assert.equal(screen(DEFAULTS, now).profile, null);
  assert.equal(screen(with_({ top: 'date' }), now).profile.name, '12月20日 (日)  15:05');
  assert.equal(screen(with_({ top: 'date', half: true }), at(20, 12, 5)).profile.name, '12月20日 (日)  午後 0:05');
  assert.equal(screen(with_({ top: 'date', half: true, english: true }), at(20, 0, 5)).profile.name, '12/20 SUN  AM 12:05');
  assert.equal(screen(DEFAULTS, now, { profile }).profile, null);
});

test('colours go out with the high byte first', () => {
  assert.deepEqual([...rgb565(Uint8ClampedArray.of(255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255))], [0xF8, 0, 0x07, 0xE0, 0, 0x1F, 0xFF, 0xFF]);
});

test('the drawing uses no character that the fonts do not have', async () => {
  const { DEVICE_TEXT, ROUND_TEXT } = await import('../src/js/lcd-state.js');
  const source = readFileSync(new URL('../src/js/lcd-draw.js', import.meta.url), 'utf8');
  // Everything Japanese in quotes is drawn; 午前 and 午後 too.
  const drawn = [...source.replace(/\/\*[\s\S]*?\*\/|\/\/.*/g, '').matchAll(/[\u3040-\u30FF\u4E00-\u9FFF]/g)].map(m => m[0]);
  assert.deepEqual([...new Set(drawn)].filter(c => !ROUND_TEXT.includes(c) || !DEVICE_TEXT.includes(c)), []);
});

test('what another version saved does not stop the screen', () => {
  assert.deepEqual(readSettings(undefined), DEFAULTS);
  assert.deepEqual(readSettings({ main: 'weather', foot: 'weather', start: 7, face: 2, light: 'off' }), with_({ main: 'clock', face: 2, light: 'off' }));
  assert.deepEqual([readSettings({ main: null }).main, readSettings({ main: 'clock', foot: 'clock' }).foot], [null, null]);
  const kept = with_({ main: null, foot: 'song', top: null, start: 1, images: ['data:image/png;base64,AA', 'lcd-patty.png'], image: 1 });
  assert.deepEqual(readSettings(JSON.parse(JSON.stringify(kept))), kept);
});

test('up to five pictures are kept to change between', () => {
  let s = addPicture(DEFAULTS, 'a');
  assert.deepEqual(s, { images: ['lcd-patty.png', 'a'], image: 1 });
  for (const url of ['b', 'c', 'd']) s = addPicture(s, url);
  // No room: the new one takes the place of the one shown.
  assert.deepEqual(addPicture({ ...s, image: 2 }, 'e'), { images: ['lcd-patty.png', 'a', 'e', 'c', 'd'], image: 2 });
  assert.deepEqual(removePicture({ ...s, image: 2 }, 0), { images: ['a', 'b', 'c', 'd'], image: 1 });
  assert.deepEqual(removePicture({ ...s, image: 4 }, 4), { images: ['lcd-patty.png', 'a', 'b', 'c'], image: 3 });
  assert.deepEqual(removePicture({ images: ['a'], image: 0 }, 0), { images: [], image: 0 });
});

test('settings that only look right are not taken', () => {
  assert.deepEqual(readSettings({ images: 'lcd-patty.png' }).images, DEFAULTS.images);
  assert.equal(readSettings({ main: 'color' }).main, 'clock', 'taken out: gives way to the clock');
});

test('the same thing is shown in one place only (12-21)', () => {
  // Read: the middle first, then the strip above. The clock and the date with the time are one.
  const read = readSettings({ top: 'date', main: 'clock', foot: 'clock' });
  assert.deepEqual([read.top, read.main, read.foot], [null, 'clock', null]);
  const songs = readSettings({ top: 'song', main: 'calendar', foot: 'song' });
  assert.deepEqual([songs.top, songs.foot], ['song', null]);
  const dates = readSettings({ top: 'date', main: 'picture', foot: 'clock' });
  assert.deepEqual([dates.top, dates.foot], ['date', null]);
  // Chosen: the new place takes it from the others.
  const moved = choose({ top: 'date', main: 'picture', foot: null }, 'main', 'clock');
  assert.deepEqual([moved.top, moved.main], [null, 'clock']);
  const song = choose({ top: 'song', main: 'clock', foot: null }, 'foot', 'song');
  assert.deepEqual([song.top, song.foot, song.main], [null, 'song', 'clock']);
  assert.deepEqual(choose({ top: 'profile', main: 'clock' }, 'main', null), { top: 'profile', main: null });
});

test('the MASTER knob is drawn only beside the name of the app', () => {
  const knob = { at: 'left', used: 'left' };
  const shown = (top, profile) => screen({ ...DEFAULTS, top }, 0, { profile, song: 'B' }).knob;
  assert.deepEqual(shown('profile', { name: 'A', knob }), knob);
  for (const top of [null, 'date', 'song']) assert.equal(shown(top, { name: 'A', knob }), null);
  assert.equal(shown('profile', { name: 'A', knob: null }), null);
});

test('the arc of the preset in use is white, the middle one too', () => {
  for (const used of ['left', 'top', 'right']) {
    const arcs = [], ctx = new Proxy({}, { get: (t, k) => t[k] ?? (k === 'stroke' ? () => arcs.push(t.strokeStyle) : () => {}), set: (t, k, v) => { t[k] = v; return true; } });
    knob(ctx, { at: used, used });
    assert.deepEqual(arcs.slice(0, 3).map(c => c !== '#5A5F6B'), ['left', 'top', 'right'].map(side => side === used));
  }
});
