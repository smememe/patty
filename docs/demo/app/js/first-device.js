// The first screen: waits for a device, and shows what is plugged in. Only until it was answered once.

import { portMatches } from './devices.js?v=57e61ce6';
import { deviceThemesForLayout, resolveDeviceTheme } from './device-themes.js?v=57e61ce6';
import { renderLayout } from './render.js?v=57e61ce6';
import { tr } from './i18n.js?v=57e61ce6';

/** The devices that are plugged in, one of each model: a second unit of a model is asked about later (F-01). */
export function foundDevices(instances, layouts, ports) {
  return Object.values(layouts)
    .filter(layout => ports.some(p => portMatches(layout, p.name)))
    .map(layout => instances.find(i => i.layout === layout.id))
    .filter(Boolean);
}

/** `devices` with the colors that were chosen: { id: color }. */
export const withColors = (devices, colors) => devices.map(d => (colors[d.id] ? { ...d, color: colors[d.id] } : d));

const el = (tag, className) => Object.assign(document.createElement(tag), { className });

function figure(layout, color) {
  const theme = resolveDeviceTheme(layout.id, color);
  const svg = renderLayout(layout, () => null, { deviceTheme: theme, idPrefix: `first-${layout.id}-` });
  const body = layout.shapes.find(s => s.type === 'rect' && s.style === 'body');
  if (body) svg.setAttribute('viewBox', `${body.x} ${body.y} ${body.w} ${body.h + (theme?.bodyDepth ?? 0)}`);
  svg.setAttribute('aria-hidden', 'true');
  return svg;
}

/**
 * `modal`: the dialog in the page. `now`: { devices, layouts, ports } as they are.
 * `done` gets null for 「あとで」, else { id, colors }: the device to show and the colors chosen.
 */
export function openFirstDevice(modal, { now, done }) {
  const $ = name => modal.querySelector(name);
  const box = $('.first-device'), stage = $('.first-figures'), row = $('.first-colors'), line = $('.first-found span');
  const add = $('.btn-filled'), later = $('.btn-tonal');
  const colors = {};
  let found = [], picked = null, drawn = null;

  const paint = () => {
    const device = found.find(d => d.id === picked);
    const colorOf = d => colors[d.id] ?? d.color;
    for (const [i, d] of found.entries()) {
      const holder = stage.children[i];
      holder.replaceChildren(figure(now().layouts[d.layout], colorOf(d)));
      if (found.length > 1) holder.setAttribute('aria-pressed', String(d.id === picked));
    }
    const on = device && resolveDeviceTheme(device.layout, colorOf(device))?.id;
    for (const b of row.children) {
      b.classList.toggle('on', b.dataset.color === on);
      b.setAttribute('aria-pressed', String(b.dataset.color === on));
    }
  };

  const drawColors = () => {
    const device = found.find(d => d.id === picked);
    const themes = device ? deviceThemesForLayout(device.layout) : [];
    row.replaceChildren(...(themes.length > 1 ? themes : []).map(t => {
      const b = el('button', 'device-color-swatch');
      Object.assign(b, { type: 'button', title: t.label });
      b.setAttribute('aria-label', t.label);
      b.dataset.color = t.id;
      b.style.background = `linear-gradient(135deg, ${t.swatch[0]} 50%, ${t.swatch[1]} 50%)`;
      b.addEventListener('click', () => { colors[device.id] = t.id; paint(); });
      return b;
    }));
  };

  const update = () => {
    const { devices, layouts, ports } = now();
    found = foundDevices(devices, layouts, ports);
    const seen = found.map(d => d.id).join('\n');
    if (seen === drawn) return;
    drawn = seen;
    if (!found.some(d => d.id === picked)) picked = found[0]?.id ?? null;
    box.classList.toggle('is-found', found.length > 0);
    add.disabled = !found.length;
    // More than one: each can be picked, for its color.
    stage.replaceChildren(...found.map(d => {
      if (found.length === 1) return el('div', 'first-figure');
      const b = el('button', 'first-figure');
      Object.assign(b, { type: 'button', title: d.name });
      b.setAttribute('aria-label', d.name);
      b.addEventListener('click', () => { picked = d.id; drawColors(); paint(); });
      return b;
    }));
    const [first] = found;
    line.textContent = !first ? '' : found.length > 1
      ? tr`${found.length}台のデバイスが見つかりました`
      : tr`${layouts[first.layout].name}が見つかりました`;
    drawColors();
    paint();
  };

  const close = answer => {
    modal.hidden = true;
    done(answer);
  };
  add.onclick = () => close({ id: picked, colors });
  later.onclick = () => close(null);
  update();
  modal.hidden = false;
  return { update, later: () => close(null) };
}
