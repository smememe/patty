// Pictures for the floating device display (macOS): one PNG per device and profile.
// Only the pictures that changed are rendered again, and nothing runs while the display is off.

import { KNOB_ACTIONS, SCREEN_RIM, isMaster, textWidth } from './render.js?v=bdb72029';
import { inPreset, usedPreset } from './preset.js?v=bdb72029';

export const FLOAT_LONG_EDGE_PX = 1600;

/** Whether the window of device `id` is up: the same rule as `Settings::shown` in float.rs. */
export function floatShows(view, devices, id) {
  if (!view?.on || !devices.some(d => d.id === id)) return false;
  const chosen = devices.filter(d => view.devices.includes(d.id));
  return (chosen.length ? chosen : devices.slice(0, 1)).some(d => d.id === id);
}

/** Binding shown for `key` (`fm1/btn.FX`) in a profile. */
export function floatBinding(config, profileId, key) {
  const slash = key.indexOf('/'), device = key.slice(0, slash);
  const profile = config?.profiles?.find(p => p.id === profileId);
  return profile?.bindings?.[inPreset(device, usedPreset(profile, device)) + key.slice(slash)] ?? null;
}

/** Whether a control does anything on a short press, and on a long one. */
const runsTap = e => Boolean(e) && hasTap(e) && !e.tapNoAction;
const runsLong = e => Boolean(e) && hasLong(e) && !e.longNoAction;
const hasTap = e => Boolean(e.tap || e.icon || e.iconImage);
const hasLong = e => Boolean(e.long || e.longIcon || e.longIconImage);

/**
 * Where the assigned controls are in the picture, as fractions of its size, with the binding key
 * each one runs. Read from the drawn SVG, since a theme may move the pads. A knob has two for each
 * direction: its title below the knob, and that side of the knob itself (right is clockwise), as far
 * out as the knob is wide. Beside another knob there is always a gap that runs nothing. A control
 * drawn in two halves has one for each: the top runs the short press, and the bottom
 * (`half: 'bottom'`) the long one. `light`: the control is dark, so it is lit up instead of darkened
 * to show that it reacts. `overKnob`: over a knob itself, where that has to be stronger.
 * @param {Element} svg from `buildCheatsheetDeviceSvg`
 * A control with only a name or an icon has none: there is nothing to run.
 * @param {(key: string) => ({ tap?: string | null, tapNoAction?: boolean, longNoAction?: boolean } | null)} assigned
 * @param {{ key: string } | null} [theme]
 */
export function floatHits(svg, deviceId, assigned, theme = null) {
  const [vx, vy, vw, vh] = svg.getAttribute('viewBox').split(' ').map(Number);
  const hits = [];
  const n = (e, name) => Number(e.getAttribute(name));
  const light = isDark(theme?.key);
  const add = (key, x, y, w, h, r, more = {}) => hits.push({
    key: `${deviceId}/${key}`, x: (x - vx) / vw, y: (y - vy) / vh, w: w / vw, h: h / vh, r: r / vw, ...more,
  });
  const controls = [...svg.querySelectorAll('[data-control]')];
  const knobs = controls.map(g => g.querySelector('.face')).filter(f => f?.tagName === 'circle')
    .map(f => ({ x: n(f, 'cx'), y: n(f, 'cy'), r: n(f, 'r') }));
  const knobShade = isDark(theme?.body) ? { light: true } : {};
  for (const g of controls) {
    const id = g.getAttribute('data-control');
    const face = g.querySelector('.face');
    if (!face || isMaster(g)) continue;
    if (face.tagName === 'circle') {
      const [cx, cy, r] = ['cx', 'cy', 'r'].map(name => n(face, name));
      const beside = knobs.filter(k => k.x !== cx && Math.abs(k.y - cy) < k.r + r).map(k => Math.abs(k.x - cx));
      const reach = Math.min(2 * r, ...beside.map(d => d * 3 / 8));
      // The sides end where the titles begin, which run what they say wherever they are pressed.
      const top = cy - r - 5, titles = cy + r + KNOB_ACTIONS.cw - KNOB_ACTIONS.height / 2;
      [[':cw', cx], [':ccw', cx - reach]].forEach(([dir, left]) => {
        const { tap: title, tapNoAction, icon, iconImage } = assigned(id + dir) ?? {};
        if (!title || tapNoAction) return;
        const w = Math.max(40, Math.min(KNOB_ACTIONS.width, textWidth(`↻ ${title}`, KNOB_ACTIONS.largest) + (icon || iconImage ? KNOB_ACTIONS.largest + 2 : 0)) + 6);
        add(id + dir, cx - w / 2, cy + r + KNOB_ACTIONS[dir.slice(1)] - KNOB_ACTIONS.height / 2, w, KNOB_ACTIONS.height, 4, knobShade);
        add(id + dir, left, top, reach, titles - top, 4, { ...knobShade, overKnob: true });
      });
    } else {
      const [x, y, w, h, r] = ['x', 'y', 'width', 'height', 'rx'].map(name => n(face, name));
      const entry = assigned(id), shade = light ? { light } : {};
      if (!g.querySelector('.face-long')) {
        if (runsTap(entry)) add(id, x, y, w, h, r, shade);
        continue;
      }
      if (runsTap(entry)) add(id, x, y, w, h / 2, r, { half: 'top', ...shade });
      if (runsLong(entry)) add(id, x, y + h / 2, w, h / 2, r, { half: 'bottom', ...shade });
    }
  }
  return hits;
}

/** Where the screen of the device is in its picture, as fractions like the hits, or null when it has none. */
export function floatScreen(svg, layout) {
  const s = layout.shapes.find(shape => shape.style === 'dashed');
  if (!s) return null;
  const [vx, vy, vw, vh] = svg.getAttribute('viewBox').split(' ').map(Number);
  const rim = SCREEN_RIM / 2;
  return { x: (s.x + rim - vx) / vw, y: (s.y + rim - vy) / vh, w: (s.w - 2 * rim) / vw, h: (s.h - 2 * rim) / vh };
}

/** Whether a colour (`#RRGGBB`) is too dark for darkening it to show. */
function isDark(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex ?? '')) return false;
  const c = parseInt(hex.slice(1), 16);
  return 0.299 * (c >> 16) + 0.587 * ((c >> 8) & 0xff) + 0.114 * (c & 0xff) < 128;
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
    for (const p of config.profiles ?? []) {
      const owner = inPreset(d.id, usedPreset(p, d.id));
      const own = Object.entries(p.bindings ?? {}).filter(([key]) => key.startsWith(`${owner}/`));
      map.set(slotOf(d.id, p.id), JSON.stringify([d, own, config.masterSwitch]));
    }
  }
  return map;
}

/**
 * @param {object} o
 * @param {() => object} o.getConfig saved config
 * @param {(config: object, device: object, profileId: string, icons: object) => ({ key: string, hits: object[], screen: object | null, drawnAs: string, render: () => Promise<string> } | null)} o.picture
 * @param {(ids: string[]) => Promise<object>} o.loadIcons
 * @param {(devices: object[], profiles: string[]) => Promise<void>} o.sendDevices
 * @param {(device: string, profile: string, pngBase64: string, hits: object[], screen: object | null, drawnAs: string) => Promise<void>} o.sendImage `drawnAs`: the device with the mark of the set in the picture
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
      const devices = config?.devices ?? [], profiles = (config?.profiles ?? []).map(p => p.id);
      await sendDevices(devices.map(d => ({ id: d.id, name: d.name || d.id })), profiles);
      const icons = await loadIcons(floatIconIds(config));
      noteEdits(config);
      const slots = devices.flatMap(device => profiles.map(profile => ({ device, profile, slot: slotOf(device.id, profile) })));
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
          .then(png => sendImage(device.id, profile, png, pic.hits ?? [], pic.screen ?? null, pic.drawnAs))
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
