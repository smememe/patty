// Pictures for the floating device display (macOS): one PNG per device and profile.
// Only the pictures that changed are rendered again, and nothing runs while the display is off.

import { deviceBodyBounds } from './cheatsheet.js';
import { textWidth } from './render.js';
import { inPreset, setsOf, sheetsOf, splitPreset } from './preset.js';

export const FLOAT_LONG_EDGE_PX = 1600;

/** Whether the window of device `id` is up: the same rule as `Settings::shown` in float.rs. */
export function floatShows(view, devices, id) {
  if (!view?.on || !devices.some(d => d.id === id)) return false;
  const chosen = devices.filter(d => view.devices.includes(d.id));
  return (chosen.length ? chosen : devices.slice(0, 1)).some(d => d.id === id);
}

/** The sheets of a device in each profile. */
export const floatSheets = (config, device) => (config?.profiles ?? []).flatMap(p => sheetsOf(setsOf(p, device)).map(s => inPreset(p.id, s.side)));

/** What a sheet of a device shows: the profile, its preset, and where the knob is when that is not on the side of the preset. */
export function floatSheet(config, sheet, device) {
  const [id, side] = splitPreset(sheet), profile = config?.profiles?.find(p => p.id === id), sets = setsOf(profile, device);
  return { profile, sets, ...(sheetsOf(sets).find(s => s.side === side) ?? { preset: side }) };
}

/** The sheets there are, for float_cache.rs: `common`, and with the device before those that not all of them have. */
const allSheets = config => [
  ...(config?.profiles ?? []).map(p => p.id),
  ...(config?.devices ?? []).flatMap(d => floatSheets(config, d.id).filter(sheet => splitPreset(sheet)[1]).map(sheet => `${d.id}/${sheet}`)),
];

/** Binding shown for `key` (`fm1/btn.FX`) on a sheet. */
export function floatBinding(config, sheet, key) {
  const slash = key.indexOf('/'), device = key.slice(0, slash);
  const { profile, preset } = floatSheet(config, sheet, device);
  return profile?.bindings?.[inPreset(device, preset) + key.slice(slash)] ?? null;
}

/**
 * Where the assigned controls are in the picture, as fractions of its size, with the binding key
 * each one runs. Read from the drawn SVG, since a theme may move the pads. A knob has two: the
 * titles of both directions below it.
 * @param {Element} svg from `buildCheatsheetDeviceSvg`
 * @param {(key: string) => ({ tap?: string | null } | null)} assigned
 */
export function floatHits(svg, deviceId, assigned) {
  const [vx, vy, vw, vh] = svg.getAttribute('viewBox').split(' ').map(Number);
  const hits = [];
  const n = (e, name) => Number(e.getAttribute(name));
  const add = (key, x, y, w, h, r) => hits.push({
    key: `${deviceId}/${key}`, x: (x - vx) / vw, y: (y - vy) / vh, w: w / vw, h: h / vh, r: r / vw,
  });
  for (const g of svg.querySelectorAll('[data-control]')) {
    const id = g.getAttribute('data-control');
    const face = g.querySelector('.face');
    if (!face) continue;
    if (face.tagName === 'circle') {
      [[':cw', 13], [':ccw', 28]].forEach(([dir, baseline]) => {
        const title = assigned(id + dir)?.tap;
        if (!title) return;
        const w = Math.max(40, Math.min(92, textWidth(`↻ ${title}`, 11)) + 8);
        add(id + dir, n(face, 'cx') - w / 2, n(face, 'cy') + n(face, 'r') + baseline - 7.5, w, 15, 4);
      });
    } else if (assigned(id)) {
      add(id, n(face, 'x'), n(face, 'y'), n(face, 'width'), n(face, 'height'), n(face, 'rx'));
    }
  }
  // Picks a preset: `picked_set` in config.rs. A little larger than it is drawn, which is small.
  for (const e of svg.querySelectorAll('[data-set]')) {
    add(`set:${e.getAttribute('data-set')}`, n(e, 'x'), n(e, 'y') - 5, n(e, 'width'), n(e, 'height') + 10, n(e, 'height') / 2);
  }
  return hits;
}

/** The body of the device in its picture, as fractions like the hits, and the colour of its edge. */
export function floatEdge(layout, theme) {
  const body = layout.shapes.find(s => s.type === 'rect' && s.style === 'body');
  if (!body || !theme) return null;
  const b = deviceBodyBounds(layout, 2, theme);
  return {
    color: parseInt(theme.pressableEdge.slice(1), 16),
    x: (body.x - b.x) / b.width,
    y: (body.y - b.y) / b.height,
    w: body.w / b.width,
    h: (body.h + (theme.bodyDepth ?? 0)) / b.height,
    r: (body.r ?? 0) / b.width,
  };
}

/** Icon image ids used anywhere in `config`. */
export function floatIconIds(config) {
  const ids = new Set();
  for (const p of config?.profiles ?? []) {
    for (const b of Object.values(p.bindings ?? {})) {
      if (b.iconImage) ids.add(b.iconImage);
      if (b.longIconImage) ids.add(b.longIconImage);
    }
  }
  return [...ids];
}

const slotOf = (device, profile) => `${device}\0${profile}`;

/** What each picture is drawn from, to tell which ones an edit touches. */
function sources(config) {
  const map = new Map();
  for (const d of config?.devices ?? []) {
    for (const sheet of floatSheets(config, d.id)) {
      const { profile: p, preset } = floatSheet(config, sheet, d.id);
      const own = Object.entries(p.bindings ?? {}).filter(([key]) => key.startsWith(`${inPreset(d.id, preset)}/`));
      map.set(slotOf(d.id, sheet), JSON.stringify([d, own, p.actionSets?.[d.id]]));
    }
  }
  return map;
}

/**
 * @param {object} o
 * @param {() => object} o.getConfig saved config
 * @param {(config: object, device: object, profileId: string, icons: object) => ({ key: string, hits: object[], edge: object | null, drawnAs: string, render: () => Promise<string> } | null)} o.picture
 * @param {(ids: string[]) => Promise<object>} o.loadIcons
 * @param {(devices: object[], profiles: string[]) => Promise<void>} o.sendDevices
 * @param {(device: string, profile: string, pngBase64: string, hits: object[], edge: object | null, drawnAs: string) => Promise<void>} o.sendImage `drawnAs`: the device in the preset in the picture
 */
export function createFloatSync({ getConfig, picture, loadIcons, sendDevices, sendImage, delayMs = 500, idleMs = 3000, flushMs = 1000, retryMs = 3000, onError = () => {} }) {
  const sent = new Map();
  let on = null;
  let timer = null;
  let running = null;
  let again = false;
  let retrying = false;
  let until = Infinity;
  let stopped = false;
  let drawnFrom = sources(getConfig());
  /** Edited in this session and not drawn since: the picture of an earlier session shows actions that are gone. */
  const edited = new Set();

  function noteEdits(config) {
    const now = sources(config);
    for (const [slot, source] of now) if (drawnFrom.get(slot) !== source) edited.add(slot);
    drawnFrom = now;
  }

  async function run() {
    if (stopped) return;
    if (running) again = true;
    else running = render();
    await running;
  }

  async function render() {
    try {
      const config = getConfig();
      const devices = config?.devices ?? [];
      await sendDevices(devices.map(d => ({ id: d.id, name: d.name || d.id })), allSheets(config));
      const icons = await loadIcons(floatIconIds(config));
      noteEdits(config);
      const slots = devices.flatMap(device => floatSheets(config, device.id).map(profile => ({ device, profile, slot: slotOf(device.id, profile) })));
      const wanted = new Set(slots.map(x => x.slot));
      const first = slots.filter(x => edited.has(x.slot));
      const rest = slots.filter(x => !edited.has(x.slot));
      const jobs = [];
      for (const { device, profile, slot } of [...first, ...rest]) {
        if (stopped) break;
        if (!on && !edited.has(slot) && performance.now() > until) break;
        const pic = picture(config, device, profile, icons);
        if (!pic || sent.get(slot) === pic.key) { edited.delete(slot); continue; }
        const job = pic.render()
          .then(png => sendImage(device.id, profile, png, pic.hits ?? [], pic.edge ?? null, pic.drawnAs))
          .then(() => { sent.set(slot, pic.key); edited.delete(slot); });
        jobs.push(job);
        // Nobody is waiting for them while it is off: one at a time.
        if (!on) await job.catch(() => {});
      }
      for (const slot of [...sent.keys()]) if (!wanted.has(slot)) sent.delete(slot);
      for (const slot of [...edited]) if (!wanted.has(slot)) edited.delete(slot);
      const failed = (await Promise.allSettled(jobs)).find(r => r.status === 'rejected');
      if (failed) throw failed.reason;
      retrying = false;
    } catch (e) {
      // Once more by itself; after that, at the next change.
      if (retrying) {
        retrying = false;
      } else {
        retrying = true;
        onError(e);
        schedule(retryMs);
      }
    } finally {
      running = null;
      if (again) { again = false; schedule(0); }
    }
  }

  function schedule(ms = delayMs) {
    clearTimeout(timer);
    timer = setTimeout(run, ms);
  }

  return {
    /** Before the page goes. Off, only the edited pictures hold it up: the others are made the next time. */
    async flush() {
      until = performance.now() + flushMs;
      try {
        if (running) await running;
        clearTimeout(timer);
        await run();
      } finally {
        until = Infinity;
      }
    },
    setOn(next) {
      const first = on === null;
      const started = next && !on;
      on = !!next;
      if (started) schedule(0);
      // Made while off too: the tray can turn it on when there is no page to make them.
      else if (first) schedule(idleMs);
    },
    changed() { retrying = false; schedule(); },
    /** Another settings file is about to be read: nothing of the old one may be drawn after it. */
    async stop() {
      stopped = true;
      clearTimeout(timer);
      if (running) await running;
    },
    resume() {
      stopped = false;
      schedule();
    },
  };
}
