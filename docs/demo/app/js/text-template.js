// Dynamic local date/time placeholder expansion for Text actions.
// Keep token set in sync with `src-tauri/src/actions.rs::expand_text_template`.

import { lang, tr } from './i18n.js?v=c09bd06f';

const LONG_DATES = lang === 'ja' ? [
  { token: '{yyyy}年{MM}月{dd}日({weekday})', label: tr('日本語') },
] : [
  // Words and numbers, in the order of the US and of the UK. The names are not texts of the Japanese app.
  { token: '{MMM} {day}, {yyyy}', label: 'US' },
  { token: '{day} {MMM} {yyyy}', label: 'UK' },
  { token: '{MM}/{dd}/{yyyy}', label: 'US (/)' },
  { token: '{dd}/{MM}/{yyyy}', label: 'UK (/)' },
];

export const TEXT_TOKEN_PRESETS = [
  { token: '{datetime}', label: tr('日時') },
  { token: '{date}', label: tr('日付') },
  { token: '{yy}{MM}{dd}', label: tr('日付 (6桁)') },
  { token: '{yyyy}{MM}{dd}', label: tr('日付 (8桁)') },
  ...LONG_DATES,
  { token: '{time}', label: tr('時刻 (-)') },
  { token: '{HH}:{mm}', label: tr('時刻 (:)') },
];

export const TEXT_TOKEN_PARTS = [
  { token: '{yyyy}', label: tr('年(4桁)') },
  { token: '{yy}', label: tr('年(2桁)') },
  { token: '{MM}', label: tr('月') },
  { token: '{dd}', label: tr('日') },
  { token: '{weekday}', label: tr('曜日') },
  { token: '{HH}', label: tr('時') },
  { token: '{mm}', label: tr('分') },
  { token: '{ss}', label: lang === 'ja' ? tr('秒') : 'Second' }, // the text is `sec` after a number,
];

const WEEKDAYS_JA = ['日', '月', '火', '水', '木', '金', '土'];
const WEEKDAYS_EN = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS_EN = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const TOKEN_RE = /\{(datetime|date|time|yyyy|yy|MMM|MM|dd|day|weekday|HH|mm|ss)\}/g;

export function hasDateTimeToken(text) {
  if (typeof text !== 'string' || !text.includes('{')) return false;
  TOKEN_RE.lastIndex = 0;
  return TOKEN_RE.test(text);
}

function pad2(n) {
  return String(n).padStart(2, '0');
}

function pad4(n) {
  return String(n).padStart(4, '0');
}

export function expandTextTemplate(text, now = new Date()) {
  if (typeof text !== 'string' || !text.includes('{')) return text ?? '';
  const fullYear = now.getFullYear();
  const yyyy = pad4(fullYear);
  const yy = pad2(((fullYear % 100) + 100) % 100);
  const MM = pad2(now.getMonth() + 1);
  const dd = pad2(now.getDate());
  const weekday = (lang === 'ja' ? WEEKDAYS_JA : WEEKDAYS_EN)[now.getDay()] ?? '';
  const HH = pad2(now.getHours());
  const mm = pad2(now.getMinutes());
  const ss = pad2(now.getSeconds());
  const map = {
    datetime: `${yyyy}-${MM}-${dd}_${HH}-${mm}-${ss}`,
    date: `${yyyy}-${MM}-${dd}`,
    time: `${HH}-${mm}-${ss}`,
    yyyy,
    yy,
    MMM: MONTHS_EN[now.getMonth()],
    MM,
    dd,
    day: String(now.getDate()),
    weekday,
    HH,
    mm,
    ss,
  };
  return text.replace(TOKEN_RE, (_, key) => map[key]);
}
