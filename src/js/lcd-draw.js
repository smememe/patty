// Draws the FM-1 screen (240 x 240): one main view, with a pill above and a pill below it.
export const SIZE = 240;
const WHITE = '#F0F4FF', DIM = '#A9AFBD', PILL = '#000';
/**
 * The looks of the text: the big digits and English, the Japanese, and the pills, each as [weight, family, step, scale].
 * `gap`: the room between the big digits, in place of the usual.
 * Letters made of dots are sharp only in whole multiples of their `step`.
 */
export const FACES = [
  { digits: [600, 'Fredoka'], text: [800, "'M PLUS Rounded 1c', 'Hiragino Maru Gothic ProN', sans-serif"], pill: [600, "system-ui, 'Hiragino Sans', sans-serif"] },
  { digits: [500, 'Inter'], text: [500, "'Noto Sans JP', 'Hiragino Sans', sans-serif"], pill: [500, "Inter, 'Noto Sans JP', 'Hiragino Sans', sans-serif"], gap: -2.5 },
  { digits: [400, 'DotGothic16', 16], text: [400, "Misaki, 'Hiragino Sans', sans-serif", 8], pill: [400, "Misaki, 'Hiragino Sans', sans-serif", 8], dots: true },
];
let face = FACES[0]; // the one being drawn with
const font = ([weight, family, step, scale = 1], n) => `${weight} ${step ? Math.max(1, Math.round(n * scale / step)) * step : n * scale}px ${family}`;
const big = n => font(face.digits, n), small = n => font(face.text, n), gapOf = usual => face.gap ?? usual, pill = (n = 17) => font(face.pill, n);
const WEEK = [...'日月火水木金土'], WEEK_EN = ['SUN', 'MON', 'TUE', 'WED', 'THU', 'FRI', 'SAT'];
/** How high the strips are: as low as their icons allow, for the most room between them. */
const STRIP = 22, BELOW = SIZE - STRIP, ON_STRIP = STRIP / 2, ICON = 18, DOT_ICON = 24;
const ICONS = {
  music: 'M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0M21 16a3 3 0 1 1-6 0a3 3 0 1 1 6 0',
  clock: 'M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M12 6v6l4 2',
};

/** The same icons made of dots: 12 rows of 12; `o` is in the accent colour. */
const ACCENT = '#F2601F';
const DOT_ICONS = {
  laptop: [
    '............',
    '.##########.',
    '.#oooooooo#.',
    '.#........#.',
    '.#........#.',
    '.#........#.',
    '.#........#.',
    '.##########.',
    '............',
    '############',
    '............',
    '............',
  ],
  monitor: [
    '############',
    '#oooooooooo#',
    '#..........#',
    '#..........#',
    '#..........#',
    '#..........#',
    '############',
    '.....##.....',
    '.....##.....',
    '...######...',
    '............',
    '............',
  ],
  music: [
    '............',
    '...#######..',
    '...#.....#..',
    '...#######..',
    '...#.....#..',
    '...#.....#..',
    '...#.....#..',
    '.###..####..',
    '#..#.#...#..',
    '#..#.#...#..',
    '.##...###...',
    '............',
  ],
  clock: [
    '....####....',
    '..##....##..',
    '.#...#....#.',
    '.#...#....#.',
    '#....#.....#',
    '#....#.....#',
    '#....####..#',
    '#..........#',
    '.#........#.',
    '.#........#.',
    '..##....##..',
    '....####....',
  ],
};

/** A time of day as [午前 or 午後 (AM or PM), '3:05']; the first is empty on a 24-hour clock.
 *  The hour after midnight and after noon is 午前0:05 and 午後0:05, but AM 12:05 and PM 12:05. */
export function clock(h, m, half, english = false) {
  const time = n => `${n}:${String(m).padStart(2, '0')}`;
  return half ? [(english ? ['AM', 'PM'] : ['午前', '午後'])[h < 12 ? 0 : 1], time(h % 12 || (english ? 12 : 0))] : ['', time(h)];
}
/** '午前 0:05' or 'AM 12:05'; '0:05' on a 24-hour clock. */
export const inWords = ([half, time]) => (half ? `${half} ${time}` : time);
/** Made of dots, 午前 and 午後 are hard to read: AM and PM are used with either date. */
const inLatin = s => s.english || Boolean(face.dots);
const nowOn = s => clock(s.now.getHours(), s.now.getMinutes(), s.half, inLatin(s));
export const date = (d, english) => (english ? `${d.getMonth() + 1}/${d.getDate()} ${WEEK_EN[d.getDay()]}` : `${d.getMonth() + 1}月${d.getDate()}日 (${WEEK[d.getDay()]})`);
/** The weeks of the month `d` is in; a week begins on `start` (0 is Sunday, 1 is Monday). 0 is an empty place. */
export function weeks(d, start = 0) {
  const first = new Date(d.getFullYear(), d.getMonth(), 1).getDay() - start + 7;
  const lead = first % 7;
  const last = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  return Array.from({ length: Math.ceil((lead + last) / 7) }, (_, w) =>
    Array.from({ length: 7 }, (_, i) => { const n = w * 7 + i - lead + 1; return n > 0 && n <= last ? n : 0; }));
}

/** Letters drawn again, as dots: in the small font the 0 looks like an 8, and the wide letters are filled in. */
const REDRAWN = {
  0: ['.#.', '#.#', '#.#', '#.#', '#.#', '#.#', '.#.'],
  M: ['#...#', '##.##', '#.#.#', '#.#.#', '#...#', '#...#', '#...#'],
  N: ['#..#', '##.#', '##.#', '#.##', '#.##', '#..#', '#..#'],
  W: ['#...#', '#...#', '#...#', '#.#.#', '#.#.#', '##.##', '#...#'],
  m: ['####.', '#.#.#', '#.#.#', '#.#.#', '#.#.#'],
  w: ['#...#', '#...#', '#.#.#', '#.#.#', '.#.#.'],
};
/** How large the dots of the small font are: it is used in two sizes. 0 for any other. */
const smallDot = ctx => (!face.dots || !ctx.font.includes('Misaki') ? 0 : parseInt(/(\d+)px/.exec(ctx.font)[1], 10) / 8);
const redrawn = (ctx, c) => (smallDot(ctx) ? REDRAWN[c] : undefined);
function letter(ctx, c, x, baseline) {
  const rows = redrawn(ctx, c);
  if (!rows) { ctx.fillText(c, x, baseline); return; }
  const side = smallDot(ctx), top = baseline + Math.round(ctx.measureText('H').actualBoundingBoxDescent) - rows.length * side;
  rows.forEach((row, j) => [...row].forEach((dot, i) => { if (dot === '#') ctx.fillRect(x + i * side, top + j * side, side, side); }));
}

const shapes = new Map();
/** The left and right edges of a letter. Measured large: Windows rounds the edges outwards to whole pixels. */
function shape(ctx, c) {
  const font = ctx.font, key = `${font} ${c}`;
  if (!shapes.has(key)) {
    ctx.font = font.replace(/([\d.]+)px/, (_, n) => `${n * 16}px`);
    const m = ctx.measureText(c);
    ctx.font = font;
    shapes.set(key, [Math.round(-m.actualBoundingBoxLeft / 16), Math.round(m.actualBoundingBoxRight / 16)]);
  }
  return shapes.get(key);
}

/** In the small font each letter has a cell of this width, and a Japanese one has two. */
const CELL = 10;
/**
 * Where each letter made of dots goes: [[letter, x]] and the width of all. The small ones are in cells.
 * Of the big ones the letters of the alphabet are set by their shapes, two dots apart; the digits keep their boxes, `gap` apart.
 */
function setDots(ctx, s, dot, gap) {
  const places = [];
  if (smallDot(ctx) === 2) {
    let cell = 0;
    // A bracket has its room in its own cell.
    for (const c of s.replaceAll(' (', '(')) {
      const w = ctx.measureText(c).width, cells = w > 12 ? 2 : 1, mine = redrawn(ctx, c);
      // The letters of one cell have their room at the right; a wide one takes as much at the left.
      if (c !== ' ') places.push([c, cell * CELL + (cells === 2 ? (2 * CELL - w) / 2 - 1 : mine?.[0].length === 5 ? -2 : 0)]);
      cell += cells;
    }
    return [places, cell * CELL - 4];
  }
  let at = 0, last = 0, shaped = false;
  for (const c of s) {
    const m = ctx.measureText(c);
    if (/[A-Za-z!'’]/.test(c)) {
      const [left, right] = shape(ctx, c), mine = redrawn(ctx, c), ink = mine ? mine[0].length * smallDot(ctx) : right - left;
      places.push([c, mine ? at : at - left]);
      at += ink; last = at; at += 2 * dot; shaped = true;
    } else {
      if (shaped) at -= dot; // the box has room of its own
      places.push([c, at]);
      at += m.width; last = at; at += gap; shaped = false;
    }
  }
  return [places, last];
}

function text(ctx, s, x, y, f, { align = 'left', color = WHITE, gap = 0 } = {}) {
  ctx.font = f; ctx.fillStyle = color; ctx.textAlign = 'left'; ctx.textBaseline = 'middle'; ctx.letterSpacing = `${gap}px`;
  if (face.dots) {
    // On whole pixels, or the squares the letters are made of get soft edges.
    ctx.letterSpacing = '0px';
    const [places, w] = setDots(ctx, s, 1, 1), middle = ctx.measureText('0');
    ctx.textBaseline = 'alphabetic';
    const down = Math.round(y + ctx.measureText('0').actualBoundingBoxAscent - middle.actualBoundingBoxAscent);
    const left = Math.round(align === 'center' ? x - w / 2 : align === 'right' ? x - w : x);
    for (const [c, at] of places) letter(ctx, c, left + Math.round(at), down);
    return w;
  }
  const w = ctx.measureText(s).width;
  ctx.fillText(s, align === 'center' ? x - (w - gap) / 2 : align === 'right' ? x - w : x, y);
  ctx.letterSpacing = '0px';
  return w;
}

/** A time in the big digits, with its colon raised to the middle of them. */
function digital(ctx, s, x, y, font, { align = 'left', gap = 0 } = {}) {
  ctx.font = font; ctx.textBaseline = 'middle'; ctx.letterSpacing = `${gap}px`;
  const middle = c => { const m = ctx.measureText(c); return (m.actualBoundingBoxDescent - m.actualBoundingBoxAscent) / 2; };
  const raise = middle('0') - middle(':');
  const parts = s.split(/(:)/).map(part => [part, ctx.measureText(part).width]);
  let at = align === 'center' ? x - (parts.reduce((sum, [, w]) => sum + w, 0) - gap) / 2 : x;
  for (const [part, w] of parts) { text(ctx, part, at, part === ':' ? y + raise : y, font, { gap }); at += w; }
}

function icon(ctx, name, x, y, size, color = WHITE) {
  if (face.dots) {
    const dot = Math.round(size / 12);
    DOT_ICONS[name].forEach((row, j) => [...row].forEach((c, i) => {
      if (c === '.') return;
      ctx.fillStyle = c === 'o' ? ACCENT : color;
      ctx.fillRect(Math.round(x) + i * dot, Math.round(y) + j * dot, dot, dot);
    }));
    return;
  }
  ctx.save(); ctx.translate(x, y); ctx.scale(size / 24, size / 24);
  ctx.strokeStyle = color; ctx.lineWidth = 2; ctx.lineCap = ctx.lineJoin = 'round';
  ctx.stroke(new Path2D(ICONS[name])); ctx.restore();
}

function box(ctx, x, y, w, h, r, color) {
  ctx.fillStyle = color; ctx.beginPath(); ctx.roundRect(x, y, w, h, r); ctx.fill();
}

const width = (ctx, s, f = pill()) => { ctx.font = f; return face.dots ? setDots(ctx, s, 1, 1)[1] : ctx.measureText(s).width; };

/** A name on the strip whose top is `y`. `plain`: it has characters that only the font of the system has. */
function namePill(ctx, { name, image, mark, dots: dotted, plain }, y = 0, end = 0) {
  const used = face;
  if (face.dots && Object.hasOwn(DOT_ICONS, dotted)) { image = null; mark = dotted; }
  if (plain && !face.dots) face = FACES[0]; // the small font of the dots has them
  const before = image || mark, room = (before ? (face.dots ? 200 : 208) : 228) - end, f = before || width(ctx, name) <= room ? pill() : pill(16);
  let label = name;
  while (label.length > 1 && width(ctx, label, f) > room) label = `${label.replace(/…$/, '').slice(0, -1)}…`;
  box(ctx, 0, y, SIZE, STRIP, 0, PILL);
  if (image) ctx.drawImage(image, 4, y + (STRIP - ICON) / 2, ICON, ICON);
  if (mark && face.dots) icon(ctx, mark, 4, y, DOT_ICON);
  else if (mark) icon(ctx, mark, 4, y + (STRIP - ICON) / 2, ICON);
  text(ctx, label, before ? (face.dots ? 34 : 28) : 6, y + ON_STRIP, f);
  face = used;
}

function datePill(ctx, s) {
  box(ctx, 0, BELOW, SIZE, STRIP, 0, PILL);
  text(ctx, date(s.now, s.english), 6, BELOW + ON_STRIP, pill());
  text(ctx, inWords(nowOn(s)), 234, BELOW + ON_STRIP, pill(), { align: 'right' });
}

const FOOT = {
  song: (ctx, s) => namePill(ctx, s.below, BELOW),
  clock: datePill,
};

const KNOB_LEFT = SIZE - 22;
/** The MASTER knob at the end of the strip above. `at`: the side it is turned to, `used`: the preset in use ('left', 'top' or 'right'). */
export function knob(ctx, { at = 'top', used = 'top' }) {
  const x = KNOB_LEFT + ICON / 2, y = STRIP / 2, turn = { left: -1, right: 1 }, rad = a => (a - 90) * Math.PI / 180;
  ctx.save();
  ctx.lineCap = 'round'; ctx.lineWidth = 1.8;
  for (const side of ['left', 'top', 'right']) {
    const middle = 105 * (turn[side] ?? 0), half = side === 'top' ? 52 : 37;
    ctx.strokeStyle = side === used ? WHITE : '#5A5F6B';
    ctx.beginPath(); ctx.arc(x, y, 8, rad(middle - half), rad(middle + half)); ctx.stroke();
  }
  ctx.fillStyle = '#474C58'; ctx.beginPath(); ctx.arc(x, y, 5, 0, 7); ctx.fill();
  const a = rad(142 * (turn[at] ?? 0));
  ctx.strokeStyle = WHITE; ctx.lineWidth = 2.2;
  ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x + 2.8 * Math.cos(a), y + 2.8 * Math.sin(a)); ctx.stroke();
  ctx.restore();
}

/** The big time, with 午前 or 午後 before it; smaller when the two would not fit. */
function bigTime(ctx, [half, time], y, k) {
  const digits = n => big(66 * n);
  if (!half) { digital(ctx, time, 120, y, digits(k), { align: 'center', gap: gapOf(3.3) * k }); return; }
  const wide = n => { ctx.font = digits(n); ctx.letterSpacing = `${gapOf(2) * n}px`; const w = ctx.measureText(time).width; ctx.letterSpacing = '0px'; return w; };
  const n = Math.min(k, k * 224 / (wide(k) + 46 * k)), w = wide(n), x = 120 - (w + 46 * n) / 2;
  text(ctx, half, x, y + 13 * n, small(20 * n));
  digital(ctx, time, x + 46 * n, y, digits(n), { gap: gapOf(2) * n });
}

/** The date in Japanese, with the day of the week 2px smaller so that it sits inside its brackets, and little room before them. */
function dayLine(ctx, s, y, k) {
  const size = 22 * k, gap = 2 * k;
  const parts = s.split(/ |(?<=\()(?=.\))|(?=\)$)/).map((part, i) => [part, small(i === 2 && !face.dots ? size - 2 : size)]);
  const room = [4 * k, -2, -2, 0]; // after the date, on either side of the day, at the end
  const widths = parts.map(([part, f], i) => { ctx.font = f; ctx.letterSpacing = `${gap}px`; const w = ctx.measureText(part).width; ctx.letterSpacing = '0px'; return w + room[i]; });
  let at = 120 - (widths.reduce((sum, w) => sum + w, 0) - gap) / 2;
  parts.forEach(([part, f], i) => { text(ctx, part, at, y, f, { gap }); at += widths[i]; });
}

// Each is given the middle (y) and the height of the room between the pills.
const MAIN = {
  clock(ctx, s, y, h) {
    const k = h > 200 ? 1.28 : h > 160 ? 1.14 : 1;
    if (s.english) text(ctx, date(s.now, true), 120, y - 35 * k, big(26 * k), { align: 'center', gap: 2 * k });
    else dayLine(ctx, date(s.now), y - 35 * k, k);
    bigTime(ctx, nowOn(s), y + 21 * k, k);
  },
  calendar(ctx, s, y, h) {
    const rows = weeks(s.now, s.start), head = h > 200;
    const row = Math.min(30, (h - (head ? 54 : 6)) / (rows.length + 1)), font = Math.min(18, Math.round(row * .7));
    let at = y - ((rows.length + 1) * row + (head ? 40 : 0)) / 2;
    if (head) {
      text(ctx, String(s.now.getMonth() + 1), 16, at + 16, small(face.dots ? 32 : 38), { gap: -3 });
      text(ctx, String(s.now.getFullYear()), 222, at + 23, small(17), { align: 'right', color: DIM });
      at += 40;
    }
    const x = i => 27 + i * 31;
    const sunday = (7 - s.start) % 7;
    WEEK.forEach((_, i) => text(ctx, s.week ? WEEK_EN[(i + s.start) % 7][0] : WEEK[(i + s.start) % 7], x(i), at + row / 2, small(font * (s.week ? .95 : .86)), { align: 'center', color: DIM }));
    rows.forEach((days, r) => days.forEach((n, i) => {
      if (!n) return;
      const cy = at + row * (r + 1.5), today = n === s.now.getDate();
      if (today) box(ctx, x(i) - 14.5, cy - row / 2, 29, row, face.dots ? 0 : 8, WHITE);
      text(ctx, String(n), x(i), cy + .5, small(font), { align: 'center', color: today ? '#000' : i === sunday ? DIM : WHITE });
    }));
  },
  picture: (ctx, s) => fill(ctx, s.image, s),
  jacket: (ctx, s) => (s.cover ? fill(ctx, s.cover, s) : record(ctx, s)),
};

/** Where a picture goes: [left, top, side]. The whole screen, which the strips then cover in part, or the square between them. */
function square({ full, profile, foot }) {
  if (full) return [0, 0, SIZE];
  const top = profile ? STRIP : 0, side = (foot ? BELOW : SIZE) - top;
  return [(SIZE - side) / 2, top, side];
}

/** In place of a cover, while nothing plays or when the song has none: a record. */
function record(ctx, s) {
  const [left, top, side] = square(s);
  ctx.save();
  ctx.translate(left, top); ctx.scale(side / 240, side / 240);
  const disc = (r, color) => { ctx.fillStyle = color; ctx.beginPath(); ctx.arc(120, 120, r, 0, 7); ctx.fill(); };
  ctx.fillStyle = '#F2A23C'; ctx.fillRect(0, 0, SIZE, SIZE);
  disc(100, '#1E1A19');
  ctx.strokeStyle = '#4A403C'; ctx.lineWidth = 3; ctx.lineCap = 'round';
  for (const r of [86, 72, 58]) for (const from of [-.35, Math.PI - .35]) { ctx.beginPath(); ctx.arc(120, 120, r, from - .9, from + .1); ctx.stroke(); }
  disc(42, '#F2601F');
  disc(7, '#1E1A19');
  ctx.restore();
}

/** The middle of a picture, as large as `square` gives. */
function fill(ctx, image, s) {
  if (!image) return;
  const { width: w, height: h } = image, side = Math.min(w, h), [left, top, room] = square(s);
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(image, (w - side) / 2, (h - side) / 2, side, side, left, top, room, room);
}

// The letters made of dots have their own sizes: few are sharp, and each looks far from the next.
// There are two: the big digits have dots of 4px, all else has dots of 2px.
/** The small lines look like the bands. */
const dotFont = size => (size < 64 ? pill(size) : big(size));
/** Writes `s` with the top of its digits at `top`; `size` is a multiple of 16, and one dot is added between the letters. Returns the width. */
function dots(ctx, s, x, top, size, { align = 'left', gap = size / 16 } = {}) {
  ctx.font = dotFont(size); ctx.textAlign = 'left'; ctx.textBaseline = 'alphabetic'; ctx.fillStyle = WHITE;
  const [places, w] = setDots(ctx, s, size / 16, gap), left = Math.round(align === 'center' ? x - w / 2 : x), down = Math.round(top + tall(ctx, size));
  for (const [c, at] of places) letter(ctx, c, left + Math.round(at), down);
  return w;
}
/** How tall the digits are. */
function tall(ctx, size) { ctx.font = dotFont(size); ctx.textBaseline = 'alphabetic'; return Math.round(ctx.measureText('0').actualBoundingBoxAscent); }

/** The time, with little room around its colon, and a smaller AM or PM before it. */
function dotTime(ctx, [half, time], top) {
  const size = 64, dot = size / 16, colon = 6, between = 8 * dot + dot, high = tall(ctx, size), [h, m] = time.split(':');
  ctx.font = big(size);
  const [a, b] = [h, m].map(part => ctx.measureText(part).width + (part.length - 1) * dot), before = half ? 44 : 0;
  // A 1 has much room at its left.
  let x = Math.round(120 - (a + dot + between + b + before) / 2) - (!half && h[0] === '1' ? dot : 0);
  if (half) {
    // Always where they are with two digits before the colon, so that nothing moves from 9:59 to 10:00.
    const left = Math.round(120 - (2 * b + dot + between + before) / 2);
    dots(ctx, half, left, top + high - tall(ctx, 32), 32);
    x = left + before + b - a;
  }
  dots(ctx, h, x, top, size);
  // The colon of the font is twice as heavy as its digits.
  const down = Math.round(high * .27);
  for (const y of [top + down, top + high - down - colon]) ctx.fillRect(Math.round(x + a + (between + dot - colon) / 2), y, colon, colon);
  dots(ctx, m, x + a + dot + between, top, size);
}

/** What goes with the big number, small and well spaced. */
const dotLine = (ctx, s, top) => dots(ctx, s, 120, top, 16, { align: 'center', gap: 2 });

const DOTS = {
  clock(ctx, s, y, h) {
    const line = tall(ctx, 16), room = h > 160 ? 34 : 26, top = Math.round(y - (line + room + tall(ctx, 64)) / 2);
    dotLine(ctx, date(s.now, s.english), top);
    dotTime(ctx, nowOn(s), top + line + room);
  },
};

/** `state`: face (of FACES), main (null for none), start, foot (null for none), profile (the name, and the image or the mark (an icon) before it, in the pill above; null for none), now, half (a 12-hour clock), english (the date and AM or PM), week (the days of the calendar in English), below (as profile, for the strip below), image, cover (of the song that plays), full (either on the whole screen, under the strips). */
export function draw(ctx, state) {
  face = FACES[state.face] ?? FACES[0];
  // Letters are measured by these: what was drawn before must not move what is drawn now.
  Object.assign(ctx, { textAlign: 'left', textBaseline: 'alphabetic', letterSpacing: '0px' });
  ctx.fillStyle = '#000';
  ctx.fillRect(0, 0, SIZE, SIZE);
  const top = state.profile ? STRIP + 6 : 0, bottom = state.foot ? BELOW - 6 : SIZE;
  if (state.main) (face.dots && DOTS[state.main] || MAIN[state.main])(ctx, state, (top + bottom) / 2, bottom - top);
  if (state.profile) namePill(ctx, state.profile, 0, state.knob ? SIZE - KNOB_LEFT : 0);
  if (state.profile && state.knob) knob(ctx, state.knob);
  if (state.foot) FOOT[state.foot](ctx, state);
}
