// Moving only the tap or only the long press of a button (E-04). A knob never comes here: it has no long press.
//
// Each of the two is one side, 'tap' or 'long', with its action, name and icon. Two sides change places,
// whichever they are, unless one of the buttons would end up with what A-02 forbids: a held key as its
// long press, or a held key as its tap beside a long press.

import { isBindingEmpty, LONG_FIELDS } from './actions-ui.js?v=46188eed';
import { tr } from './i18n.js?v=46188eed';

/** How long a button is held, without leaving it, before it splits and one side of it is taken instead of the whole; the same for the button it is kept over. */
export const SIDE_HOLD_MS = 1000;

/** How long the pointer stays on the other side of the taken button before that is the one that is taken. */
export const SIDE_SETTLE_MS = 200;

/** How long one side is kept over a button that cannot take it before a dialog says why. */
export const REFUSAL_HOLD_MS = 2000;

/** What the tap keeps, and where the long press keeps the same thing. */
const TO_LONG = {
  press: 'longPress',
  pressDraft: 'longPressDraft',
  label: 'longLabel',
  icon: 'longIcon',
  iconImage: 'longIconImage',
  highlight: 'longHighlight',
  highlightStart: 'longHighlightStart',
  highlightEnd: 'longHighlightEnd',
};

const isSet = v => v !== undefined && v !== null && v !== '' && v !== false;
const isHold = a => a?.type === 'key' && !!a.hold;
const tapFits = b => !!b?.press && !isHold(b.press);
const nameOn = (side, tap) => (side === 'long' ? TO_LONG[tap] : tap);

export const hasLongPress = b => LONG_FIELDS.some(f => isSet(b?.[f]));

/** Whether there is anything on that side to take. */
export const hasSide = (b, side) => Object.keys(TO_LONG).some(tap => isSet(b?.[nameOn(side, tap)]));

/** The side to take from `b` when `side` was pointed at: with nothing there it is the other one, and null when both are empty. */
export function sideToTake(b, side) {
  const other = side === 'tap' ? 'long' : 'tap';
  return [side, other].find(s => hasSide(b, s)) ?? null;
}

/** `b` with what `source` has on `sourceSide` in place of its own `side`. */
function withSide(b, side, source, sourceSide) {
  const next = structuredClone(b ?? {});
  for (const tap of Object.keys(TO_LONG)) {
    const value = source?.[nameOn(sourceSide, tap)];
    if (isSet(value)) next[nameOn(side, tap)] = structuredClone(value);
    else delete next[nameOn(side, tap)];
  }
  return next;
}

const isAllowed = b => !isHold(b.longPress) && !(isHold(b.press) && hasLongPress(b));

/** Both buttons after the two sides changed places (null: empty), or null when they cannot. */
export function swapSides(from, fromSide, to, toSide) {
  const a = withSide(from, fromSide, to, toSide);
  const b = withSide(to, toSide, from, fromSide);
  if (!isAllowed(a) || !isAllowed(b)) return null;
  return { from: isBindingEmpty(a) ? null : a, to: isBindingEmpty(b) ? null : b };
}

/** Why the two sides cannot change places, or null when they can. It is always about a held key: `button` is the one that has it, and `text` follows its name in the sentence. */
export function sideRefusal(from, fromSide, to, toSide) {
  const a = withSide(from, fromSide, to, toSide);
  const b = withSide(to, toSide, from, fromSide);
  if (isAllowed(a) && isAllowed(b)) return null;
  const unless = (b, then) => ({ button: b, text: tr`は、押している間入力し続ける設定がオンになっています。設定をオフにすると、${then}` });
  /** `after`: what `own` became, with the side `side` that came from `other`. */
  const why = (after, own, side, other) => {
    if (isAllowed(after)) return null;
    if (isHold(after.longPress)) return side === 'long' ? unless(other, tr('ほかのボタンの長押しに設定できます')) : unless(own, tr('ほかのボタンの長押しに設定できます'));
    return side === 'long' ? unless(own, tr('長押しにアクションを設定できます')) : unless(other, tr('長押しのあるボタンに設定できます'));
  };
  return why(b, to, toSide, from) ?? why(a, from, fromSide, to);
}

/** Whether the tap of `from` may be pasted as the long press of `to`, which can be empty. */
export const fitsLongPress = (from, to) => tapFits(from) && !isHold(to?.press);

/** `to` with the tap of `from` as its long press, in place of what was there. */
export const withLongPress = (to, from) => withSide(to, 'long', from, 'tap');
