// Builds src/js/icon-data.js from the Lucide SVGs in src/icons (ISC, see src/icons/LICENSE-lucide.txt).
// Run: node tools/make_icons.mjs
import { readFileSync, writeFileSync } from 'node:fs';

// [group label, [[icon name, Japanese name], ...]]
const GROUPS = [
  ['図形', [['square', '四角'], ['square-filled', '四角 (塗り)'], ['square-half', '四角 (半分の濃さ)'], ['square-half-noborder', '四角 (半分の濃さ・枠なし)'], ['circle', '丸'], ['circle-filled', '丸 (塗り)'], ['circle-half', '丸 (半分の濃さ)'], ['circle-half-noborder', '丸 (半分の濃さ・枠なし)'], ['dot-filled', '小さい黒丸'], ['dot-outline', '小さい丸'], ['dot-half', '小さい丸 (半分の濃さ)'], ['dot-half-noborder', '小さい丸 (半分の濃さ・枠なし)'], ['triangle', '三角'], ['triangle-filled', '三角 (塗り)'], ['diamond', 'ひし形'], ['diamond-filled', 'ひし形 (塗り)'], ['pentagon', '五角形'], ['pentagon-filled', '五角形 (塗り)'], ['hexagon', '六角形'], ['hexagon-filled', '六角形 (塗り)']]],
  ['描く', [['pen', 'ペン'], ['pen-tool', 'ペンツール'], ['pencil', '鉛筆'], ['brush', 'ブラシ'], ['eraser', '消しゴム'], ['paint-bucket', 'バケツ'], ['pipette', 'スポイト'], ['highlighter', 'マーカー'], ['droplet', '水彩'], ['sparkles', 'デコレーション'], ['blend', '色混ぜ'], ['stamp', 'コピースタンプ'], ['type', '文字'], ['ruler', '定規'], ['slash', '直線'], ['spline', '曲線'], ['layout-panel-left', 'コマ枠'], ['square-split-horizontal', '枠線カット'], ['grid-3x3', 'グリッド'], ['lasso', '投げ縄'], ['lasso-polygon', '折れ線選択'], ['lasso-select', '投げ縄選択'], ['square-dashed', '矩形選択'], ['circle-select', '円形選択'], ['wand-sparkles', '自動選択'], ['mouse-pointer-2', 'オブジェクト'], ['spline-pointer', '制御点'], ['pen-line', '線修正'], ['crop', '切り抜き'], ['move', '移動'], ['scissors', 'ハサミ'], ['zoom-in', '拡大'], ['zoom-out', '縮小'], ['hand', '手 (パー)'], ['rotate-ccw', '左に回転'], ['rotate-cw', '右に回転'], ['flip-vertical-2', '左右反転'], ['flip-horizontal-2', '上下反転'], ['maximize', '全体表示'], ['layers', 'レイヤー'], ['eye', '表示'], ['eye-off', '非表示'], ['lock', 'ロック'], ['lock-open', 'ロック解除'], ['copy', '複製'], ['trash-2', '削除'], ['box', '立方体']]],
  ['ブラシ・トーン', [['crosshatch', 'カケアミ'], ['crosshatch-sparse', 'カケアミ (粗い)'], ['crosshatch-large', 'カケアミ (大)'], ['crosshatch-upright', 'カケアミ (縦横)'], ['lattice-fine', '格子 (細かい)'], ['lattice-2', '格子 (井の字)'], ['lattice-2-diag', '格子 (斜め)'], ['lattice-framed', '格子 (枠つき)'], ['lines-cross-2', '線 (2本ずつ交差)'], ['lines-cross-3', '線 (3本ずつ交差)'], ['lines-cross-2-diag', '線 (2本ずつ交差・斜め)'], ['lines-cross-3-diag', '線 (3本ずつ交差・斜め)'], ['double-line-v', '二重線 (縦)'], ['triple-line-v', '三重線 (縦)'], ['lines-v-4', '縦線 (4本)'], ['slant-2', '斜線 (2本)'], ['slant-3', '斜線 (3本)'], ['slant-4', '斜線 (4本)'], ['line-dashed-diag', '破線 (斜め)'], ['brick-wall', 'レンガ'], ['grip', 'トーン (点)'], ['dots-shrinking', '点 (大中小)'], ['align-justify', 'トーン (線)'], ['tone-slant', 'トーン (斜線)'], ['tone-v', 'トーン (縦線)'], ['tone-h', 'トーン (横線)'], ['checkerboard', '市松'], ['houndstooth', '千鳥格子'], ['gingham', 'チェック柄 (濃淡)'], ['rope', '縄'], ['gradient-steps', 'グラデーション'], ['focus-lines-edge', '集中線'], ['focus-lines', '集中線 (フラッシュ)'], ['loader', '集中線 (粗い)'], ['speed-lines', '流線'], ['speed-lines-left', '流線 (左から)'], ['speed-lines-steps', '流線 (階段)'], ['spatter', 'スパッタリング'], ['sparkle', 'フラッシュ']]],
  ['漫画・モチーフ', [['message-circle', '吹き出し (丸)'], ['balloon-cloud', 'フキダシ (もこもこ)'], ['balloon-egg', 'フキダシ (たまご形)'], ['balloon-spiky', 'フキダシ (とげとげ)'], ['burst-balloon', 'ウニフラ・破裂フキダシ'], ['spike-bolt', 'ギザギザ (稲妻)'], ['lines-taper', '勢い線 (3本)'], ['notice-lines', '気づき線'], ['text-ha', '描き文字 (はっ)'], ['text-do', '描き文字 (ド)'], ['zigzag-swoosh', 'はね線'], ['drops-pair', 'しずく 2つ'], ['zap', '稲妻'], ['hair-strand', '毛束'], ['hair-strand-fork', '毛束 (二又)'], ['hair-gloss', '髪のつや (ギザギザ)'], ['star', '星'], ['star-filled', '星 (塗り)'], ['heart', 'ハート'], ['heart-filled', 'ハート (塗り)'], ['twinkle', 'きらめき'], ['highlight-chain', '連続ハイライト'], ['bow', 'リボン (蝶結び)'], ['streamer', 'リボン (くるくる)'], ['confetti', '紙吹雪'], ['bear', 'くま'], ['petal-flower-upright', '花 (十字)'], ['petal-flower-upright-core', '花 (十字・芯あり)'], ['flower', '花'], ['leaf', '葉'], ['window', '窓'], ['curtain', 'カーテン'], ['building', 'ビル'], ['user', '人'], ['shirt', '服 (Tシャツ)'], ['gown-2', '服 (ドレス)'], ['glasses', 'メガネ'], ['necktie', 'ネクタイ'], ['smile', '笑顔'], ['sun', '太陽'], ['moon', '月'], ['sword', '剣']]],
  ['操作', [['letter-a', 'アクション (A)'], ['corner-down-left', 'Enter'], ['undo-2', '取り消し'], ['redo-2', 'やり直し'], ['save', '保存'], ['folder-open', '開く'], ['clipboard-paste', '貼り付け'], ['search', '検索'], ['printer', '印刷'], ['plus', 'プラス'], ['minus', 'マイナス'], ['x', 'バツ'], ['arrow-up', '上'], ['arrow-down', '下'], ['arrow-left', '左'], ['arrow-right', '右'], ['arrow-up-down', '上下'], ['arrow-left-right', '左右'], ['ellipsis', 'その他'], ['menu', 'メニュー'], ['maximize-2', '広げる'], ['minimize-2', '縮める'], ['floating-window', 'ウィンドウ'], ['external-link', '外部リンク'], ['settings', '設定'], ['wrench', 'レンチ'], ['hammer', 'ハンマー'], ['mouse-click-left', '左クリック'], ['mouse-click-right', '右クリック'], ['mouse-click-middle', '中クリック'], ['mouse-click-double', 'ダブルクリック'], ['mouse-click-double-2', 'ダブルクリック (数字の 2)'], ['mouse', 'マウス'], ['pointer', '指'], ['info', '情報'], ['play', '再生'], ['pause', '一時停止'], ['circle-stop', '停止']]],
  ['仕事・連絡', [['calendar', 'カレンダー'], ['clock', '時計'], ['timer', 'タイマー'], ['square-check', 'チェックボックス'], ['list-checks', 'タスク'], ['clipboard-list', 'クリップボード'], ['clipboard-check', 'クリップボード (済み)'], ['mark-sumi', '済'], ['sticky-note', '付せん'], ['notebook-pen', 'ノート'], ['bookmark', 'しおり'], ['lightbulb', 'ひらめき'], ['file', 'ファイル'], ['file-plus', '新しいファイル'], ['files', 'ファイル (複数)'], ['folder', 'フォルダ'], ['folder-plus', '新しいフォルダ'], ['archive', 'アーカイブ'], ['paperclip', '添付'], ['download', 'ダウンロード'], ['upload', 'アップロード'], ['mail', 'メール'], ['inbox', '受信箱'], ['reply', '返信'], ['forward', '転送'], ['video', 'ビデオ通話']]],
  ['パソコン・音・映像', [['service-discord', 'Discord'], ['service-line', 'LINE'], ['service-x', 'X'], ['service-bird', '鳥'], ['service-bluesky', 'Bluesky'], ['service-instagram', 'Instagram'], ['service-tiktok', 'TikTok'], ['service-clipstudio', 'クリスタ'], ['service-sai', 'SAI'], ['service-ibis', 'アイビス'], ['service-dropbox', 'Dropbox'], ['service-steam', 'Steam'], ['gamepad-2', 'ゲーム'], ['app-window', 'アプリ'], ['monitor', 'パソコン'], ['laptop', 'ノートパソコン'], ['smartphone', 'スマホ'], ['languages', '翻訳'], ['skip-back', '前へ'], ['skip-forward', '次へ'], ['repeat', '繰り返し'], ['shuffle', 'シャッフル'], ['volume-2', '音量'], ['volume-x', 'ミュート'], ['mic', 'マイク'], ['music', '音楽'], ['service-spotify', 'Spotify'], ['trumpet', 'ラッパ'], ['drum', 'ドラム'], ['drum-burst', 'ドラム (連打)'], ['cymbal', 'シンバル'], ['hi-hat', 'ハイハット'], ['impact', '衝撃'], ['clap', '拍手'], ['hand-clap', '拍手 (大勢)'], ['video-play', '動画'], ['service-twitch', 'Twitch'], ['service-obs', 'OBS'], ['camera', 'カメラ'], ['image', '画像'], ['images', '画像 (複数)']]],
  ['アルファベット', [['letter-square-a', 'A'], ['letter-square-b', 'B'], ['letter-square-c', 'C'], ['letter-square-d', 'D'], ['letter-square-e', 'E'], ['letter-square-f', 'F'], ['letter-square-g', 'G'], ['letter-square-h', 'H'], ['letter-square-i', 'I'], ['letter-square-j', 'J'], ['letter-square-k', 'K'], ['letter-square-l', 'L'], ['letter-square-m', 'M'], ['letter-square-n', 'N'], ['letter-square-o', 'O'], ['letter-square-p', 'P'], ['letter-square-q', 'Q'], ['letter-square-r', 'R'], ['letter-square-s', 'S'], ['letter-square-t', 'T'], ['letter-square-u', 'U'], ['letter-square-v', 'V'], ['letter-square-w', 'W'], ['letter-square-x', 'X'], ['letter-square-y', 'Y'], ['letter-square-z', 'Z']]],
];

// No longer offered in the picker. The drawings stay so buttons that already use them keep their icon.
const UNLISTED = [
  'alarm-clock', 'at-sign', 'axis-3d', 'badge', 'balloon-notched', 'baseball', 'basketball', 'battery',
  'bell', 'bluetooth', 'book-open', 'border-thin-bottom', 'border-thin-left', 'border-thin-right',
  'border-thin-top', 'border-tone-h', 'border-tone-v', 'bot', 'briefcase', 'brush-cleaning', 'building-2',
  'calculator', 'calendar-check', 'calendar-days', 'candelabra', 'castle', 'cat', 'chart-column',
  'chart-line', 'check', 'chevron-down', 'chevron-left', 'chevron-right', 'chevron-up', 'circle-check',
  'circle-dashed', 'circle-pair', 'circle-pair-filled', 'circle-pair-half', 'circle-pair-half-noborder',
  'circle-question-mark', 'clapperboard', 'cloud', 'cloud-square', 'code', 'coffee', 'coins', 'contact',
  'contrast', 'credit-card', 'crown', 'diamond-half', 'diamond-half-noborder', 'dog', 'door',
  'dots-diamond', 'dots-square', 'dots-three', 'dotted-disc', 'dotted-disc-small', 'double-line-diag',
  'double-line-h', 'dragon', 'dress', 'droplets', 'face-displeased', 'file-text', 'film', 'flag',
  'flower-2', 'frill', 'frill-2', 'gift', 'globe', 'gown', 'gown-3', 'gradient-steps-noborder',
  'hair-bangs', 'hand-fist', 'hand-peace', 'hard-drive', 'hat', 'headphones', 'heart-half',
  'heart-half-noborder', 'hexagon-half', 'hexagon-half-noborder', 'highlight', 'history', 'horse',
  'hourglass', 'house', 'key', 'keyboard', 'kimono', 'lamp-desk', 'lines-h-4', 'link', 'list-todo',
  'log-out', 'magic-wand', 'map-pin', 'megaphone', 'message-circle-more', 'message-square',
  'message-square-more', 'mountain', 'move-3d', 'note', 'package', 'paintbrush', 'palette', 'pentagon-half',
  'pentagon-half-noborder', 'person-standing', 'petal-flower', 'petal-flower-core', 'phone', 'piano-keys',
  'pin', 'podcast', 'potion', 'power', 'presentation', 'receipt', 'refresh-cw', 'rotate-3d',
  'rss', 'sailor-uniform', 'scales', 'scallop-diag', 'scallop-diag-2', 'scallop-h', 'send',
  'service-blender', 'service-niconico', 'service-notion', 'service-pixiv', 'share-2', 'shield',
  'shield-western', 'shirt-collar', 'shopping-cart', 'skirt', 'sneaker', 'soccer-ball',
  'speed-lines-bottom', 'speed-lines-right', 'speed-lines-top', 'spike-arc', 'split-bottom', 'split-left',
  'split-right', 'split-top', 'spray-can', 'sprout', 'square-kanban', 'square-pair', 'square-pair-filled',
  'square-pair-half', 'square-pair-half-noborder', 'star-half', 'star-half-noborder', 'star-pair',
  'star-pair-filled', 'star-pair-half', 'star-pair-half-noborder', 'star-soft', 'sun-dim', 'table',
  'tablet', 'tag', 'target', 'terminal', 'thumbs-down', 'thumbs-up', 'toggle-left', 'toggle-right', 'trees',
  'triangle-alert', 'triangle-half', 'triangle-half-noborder', 'triangle-pair', 'triangle-pair-filled',
  'triangle-pair-half', 'triangle-pair-half-noborder', 'triple-line-diag', 'triple-line-h', 'trousers',
  'truck', 'tv', 'twinkle-dots', 'users', 'utensils', 'waves', 'wifi',
];

const inner = name => {
  const svg = readFileSync(new URL(`../src/icons/${name}.svg`, import.meta.url), 'utf8');
  const body = svg.slice(svg.indexOf('>', svg.indexOf('<svg')) + 1, svg.lastIndexOf('</svg>'));
  return body.replace(/\s*\n\s*/g, '').trim();
};

const icons = {};
for (const [, items] of GROUPS) for (const [name] of items) icons[name] = inner(name);
for (const name of UNLISTED) icons[name] = inner(name);

const out = `// Generated by tools/make_icons.mjs from Lucide (https://lucide.dev, ISC License). Do not edit.
// Each value is the inner markup of a 24×24 stroke icon (stroke="currentColor").

export const ICON_GROUPS = ${JSON.stringify(GROUPS.map(([label, items]) => ({ label, items: items.map(([name, ja]) => ({ name, ja })) })), null, 2)};

export const ICONS = ${JSON.stringify(icons, null, 2)};
`;
writeFileSync(new URL('../src/js/icon-data.js', import.meta.url), out);
console.log(`icons: ${Object.keys(icons).length - UNLISTED.length} (+${UNLISTED.length} unlisted)`);
