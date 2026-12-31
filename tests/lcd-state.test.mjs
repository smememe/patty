import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { addPicture, asChosen, choose, covered, DEFAULTS, focusAfterSync, readSettings, removePicture, rgb565, screen, stripOptions, wantsSong } from '../src/js/lcd-state.js';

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

test('a strip that is hidden is left out, and what it was set to is kept', () => {
  const now = at(20, 10, 0), set = with_({ main: 'jacket', top: 'date', foot: 'song', topHidden: true }), s = screen(set, now, { song: 'A' });
  assert.deepEqual([s.main, s.profile, s.foot, s.below.name], ['jacket', null, 'song', 'A']);
  const both = screen({ ...set, footHidden: true }, now, { song: 'A' });
  assert.deepEqual([both.main, both.profile, both.foot, both.below], ['jacket', null, null, null]);
  assert.deepEqual([readSettings(set).top, readSettings(set).topHidden, readSettings({ top: 'date' }).topHidden], ['date', true, false]);
  assert.equal(wantsSong(with_({ main: 'clock', foot: 'song', footHidden: true })), false);
  // Choosing for either strip shows both as they are set, and choosing the middle does not.
  const all = { ...set, footHidden: true };
  assert.deepEqual(['top', 'foot', 'main'].map(key => choose(all, key, null)).map(s => [s.topHidden, s.footHidden]), [[false, false], [false, false], [true, true]]);
});

test('the window shows the strips as they were chosen while they are hidden', () => {
  const now = at(20, 10, 0), set = with_({ main: 'jacket', top: 'date', foot: 'song', topHidden: true, footHidden: true });
  const seen = screen(asChosen(set), now, { song: 'A' });
  assert.deepEqual([seen.profile.name, seen.foot, seen.below.name], ['12月20日 (日)  10:00', 'song', 'A']);
  assert.deepEqual([set.topHidden, set.footHidden], [true, true], 'what is saved still says that they are hidden');
  const none = screen(asChosen(with_({ main: 'clock', topHidden: true })), now);
  assert.deepEqual([none.profile, none.foot], [null, null]);
});

test('the time in a strip that gave way to the clock is still known', () => {
  assert.deepEqual(covered({ main: 'clock', top: 'date', foot: 'song' }), { top: 'date' });
  assert.deepEqual(covered({ main: 'calendar', top: 'date', foot: 'song' }), {});
  assert.deepEqual([covered(undefined), covered({ main: 'clock', top: 'other' })], [{}, {}]);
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

test('strip menu items follow state changes when the middle switches to or from the clock', () => {
  const topValues = [null, 'profile', 'date', 'song'];
  const footValues = [null, 'clock', 'song'];

  // Before switching: calendar in middle, date on top -> date is checked and enabled.
  const beforeTop = stripOptions(with_({ main: 'calendar', top: 'date', foot: null }), 'top', topValues);
  assert.deepEqual(beforeTop, [
    { value: null, checked: false, disabled: false },
    { value: 'profile', checked: false, disabled: false },
    { value: 'date', checked: true, disabled: false },
    { value: 'song', checked: false, disabled: false },
  ]);

  // After MASTER switches middle to clock: top is cleared by readSettings, date becomes disabled, none is checked.
  const afterClock = readSettings({ main: 'clock', top: 'date', foot: null });
  const afterTop = stripOptions(afterClock, 'top', topValues);
  assert.deepEqual(afterTop, [
    { value: null, checked: true, disabled: false },
    { value: 'profile', checked: false, disabled: false },
    { value: 'date', checked: false, disabled: true },
    { value: 'song', checked: false, disabled: false },
  ]);

  // Foot strip with clock in middle: clock item is disabled, song stays enabled.
  const footWithClock = stripOptions(with_({ main: 'clock', top: 'profile', foot: null }), 'foot', footValues);
  assert.deepEqual(footWithClock, [
    { value: null, checked: true, disabled: false },
    { value: 'clock', checked: false, disabled: true },
    { value: 'song', checked: false, disabled: false },
  ]);

  // Switching middle away from clock re-enables the time item in the strip.
  const footAfterAway = stripOptions(with_({ main: 'picture', top: 'profile', foot: null }), 'foot', footValues);
  assert.equal(footAfterAway.find(o => o.value === 'clock').disabled, false);

  // Song shown in the other strip disables song here too.
  const footWithTopSong = stripOptions(with_({ main: 'calendar', top: 'song', foot: null }), 'foot', footValues);
  assert.equal(footWithTopSong.find(o => o.value === 'song').disabled, true);
});

test('keyboard focus stays on the same strip item unless it becomes disabled', () => {
  const options = stripOptions(with_({ main: 'clock', top: 'profile', foot: null }), 'top', [null, 'profile', 'date', 'song']);
  // Opened with mouse (no focused item): stays unfocused.
  assert.equal(focusAfterSync(options, -1), -1);
  // Focused item is still enabled: keep its position.
  assert.equal(focusAfterSync(options, 3), 3);
  // Focused item (index 2: 'date') became disabled: move to the checked enabled item (index 1: 'profile').
  assert.equal(focusAfterSync(options, 2), 1);
  // When no item is checked (fallback): move to the first enabled item.
  const unchecked = options.map(o => ({ ...o, checked: false }));
  assert.equal(focusAfterSync(unchecked, 2), 0);
});

test('a screen that was never set starts in the language of the app, and a set one keeps its own', async () => {
  const { FIRST } = await import('../src/js/lcd-state.js');
  assert.equal(FIRST.english, false);
  const script = `globalThis.__PATTY_I18N__ = { lang: 'en', texts: {} };
    const { FIRST, readSettings } = await import('./src/js/lcd-state.js');
    console.log(JSON.stringify([readSettings(FIRST).english, readSettings({ top: 'date' }).english]));`;
  const { execFileSync } = await import('node:child_process');
  const out = execFileSync(process.execPath, ['--input-type=module', '-e', script], { cwd: new URL('..', import.meta.url), encoding: 'utf8' });
  assert.deepEqual(JSON.parse(out), [true, false]);
});
