// The icons of what the screen of the FM-1 shows, drawn with a part of them in orange.
import { ICONS } from './icon-data.js?v=57e61ce6';

/** Which parts of an icon are drawn in orange, counted from 0. */
export const ACCENT = {
  'app-window': [1, 2, 3], clock: [1], 'calendar-days': [4, 5, 6, 7, 8, 9],
  image: [1], music: [1, 2],
};

/** The inside of the icon, the orange parts first: under the rest, so that their ends do not show on the outline. */
export function accented(name) {
  const parts = ICONS[name].match(/<\w[^>]*>/g), orange = ACCENT[name];
  return [...orange.map(i => parts[i].replace(/^<\w+/, tag => `${tag} class="accent"`)), ...parts.filter((_, i) => !orange.includes(i))].join('');
}
