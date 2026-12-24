// Dynamic local date/time placeholder expansion for Text actions.
// Keep token set in sync with `src-tauri/src/actions.rs::expand_text_template`.

export const TEXT_TOKEN_PRESETS = [
  { token: '{datetime}', label: '日時' },
  { token: '{date}', label: '日付' },
  { token: '{yy}{MM}{dd}', label: '日付 (6桁)' },
  { token: '{yyyy}{MM}{dd}', label: '日付 (8桁)' },
  { token: '{yyyy}年{MM}月{dd}日({weekday})', label: '日本語' },
  { token: '{time}', label: '時刻 (-)' },
  { token: '{HH}:{mm}', label: '時刻 (:)' },
];

export const TEXT_TOKEN_PARTS = [
  { token: '{yyyy}', label: '年(4桁)' },
  { token: '{yy}', label: '年(2桁)' },
  { token: '{MM}', label: '月' },
  { token: '{dd}', label: '日' },
  { token: '{weekday}', label: '曜日' },
  { token: '{HH}', label: '時' },
  { token: '{mm}', label: '分' },
  { token: '{ss}', label: '秒' },
];

const WEEKDAYS_JA = ['日', '月', '火', '水', '木', '金', '土'];
const TOKEN_RE = /\{(datetime|date|time|yyyy|yy|MM|dd|weekday|HH|mm|ss)\}/g;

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
  const weekday = WEEKDAYS_JA[now.getDay()] ?? '';
  const HH = pad2(now.getHours());
  const mm = pad2(now.getMinutes());
  const ss = pad2(now.getSeconds());
  const map = {
    datetime: `${yyyy}-${MM}-${dd}_${HH}-${mm}-${ss}`,
    date: `${yyyy}-${MM}-${dd}`,
    time: `${HH}-${mm}-${ss}`,
    yyyy,
    yy,
    MM,
    dd,
    weekday,
    HH,
    mm,
    ss,
  };
  return text.replace(TOKEN_RE, (_, key) => map[key]);
}
