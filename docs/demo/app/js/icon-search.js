// Finds built-in icons by Japanese words: the name, its reading, and other words people use for it.

import { ICON_GROUPS } from './icon-data.js?v=c09bd06f';

/** icon name -> readings and other words. Katakana and hiragana count as the same, so one is enough. */
const WORDS = {
  square: 'しかく 正方形', circle: 'まる 円', 'dot-filled': 'くろまる てん 中黒', 'dot-outline': 'ちいさいまる てん', 'dot-half': 'ちいさいまる てん', 'dot-half-noborder': 'ちいさいまる てん', triangle: 'さんかく', star: 'ほし スター お気に入り', heart: 'はーと 好き お気に入り', diamond: 'ひしがた ダイヤ', pentagon: 'ごかくけい ごかっけい', hexagon: 'ろっかくけい',
  'message-circle': 'ふきだし まる コメント チャット メッセージ セリフ LINE',
  pen: 'ぺん 描く かく 書く 編集', 'pen-tool': 'つけペン ベクター パス', pencil: 'えんぴつ 描く かく 書く 編集 下描き したがき', brush: 'ぶらし ふで 塗る ぬる', spatter: 'しぶき 飛沫', eraser: 'けしごむ 消す けす', 'paint-bucket': '塗りつぶし ぬりつぶし ベタ', pipette: '色を取る いろ', highlighter: '蛍光ペン けいこうペン', droplet: 'すいさい しずく 水 みず ぼかし', sparkles: 'きらきら AI 飾り かざり', blend: 'いろまぜ 混色 こんしょく', stamp: 'スタンプ はんこ 判子',
  lasso: 'なげなわ 選択 せんたく', 'lasso-polygon': 'おれせんせんたく 多角形 たかくけい なげなわ 投げ縄 ポリゴン', 'lasso-select': 'なげなわせんたく', 'square-dashed': 'くけいせんたく 四角 範囲 はんい', 'circle-select': 'えんけいせんたく 楕円選択 だえんせんたく 丸 まる 円 範囲 はんい', 'wand-sparkles': 'じどうせんたく 魔法 まほう 杖 つえ', 'mouse-pointer-2': '矢印 やじるし カーソル ポインタ 選択 せんたく', 'spline-pointer': 'せいぎょてん', 'pen-line': 'せんしゅうせい', crop: 'きりぬき トリミング', move: 'いどう 動かす うごかす', scissors: 'はさみ カット 切り取り きりとり 切る きる',
  'zoom-in': 'かくだい ズーム 虫眼鏡 むしめがね', 'zoom-out': 'しゅくしょう ズーム 虫眼鏡 むしめがね', hand: 'てのひら 手のひら ぱー ゆび 指 ポーズ 手 移動 いどう', 'rotate-ccw': 'ひだりにかいてん', 'rotate-cw': 'みぎにかいてん', 'flip-horizontal-2': 'じょうげはんてん', 'flip-vertical-2': 'さゆうはんてん', maximize: 'ぜんたいひょうじ 全画面 ぜんがめん',
  layers: '重ねる かさねる', eye: 'ひょうじ 目 見る みる', 'eye-off': 'ひひょうじ 目 隠す かくす', lock: '鍵 かぎ', 'lock-open': 'ロックかいじょ 鍵 かぎ', copy: 'ふくせい コピー', 'trash-2': 'さくじょ ゴミ箱 ごみばこ 消す けす',
  type: 'もじ テキスト フォント 入力 にゅうりょく', ruler: 'じょうぎ ものさし', grip: 'てん', 'align-justify': 'せん', 'gradient-steps': 'グラデ', 'brick-wall': '壁 かべ', 'grid-3x3': '格子 こうし マス目 ますめ', slash: 'ちょくせん せん', spline: 'きょくせん せん', 'layout-panel-left': 'こまわく コマ割り こまわり', 'square-split-horizontal': 'わくせんかっと コマ割り こまわり 分割 ぶんかつ', 'focus-lines-edge': 'しゅうちゅうせん', 'focus-lines': 'しゅうちゅうせん', loader: 'しゅうちゅうせん あらい', 'speed-lines': 'りゅうせん スピード線', zap: 'いなずま 雷 かみなり マクロ 電気 でんき',
  crosshatch: '斜線', 'crosshatch-sparse': 'あらい 斜線', 'crosshatch-large': '斜線',
  'double-line-v': 'にじゅうせん たて', 'triple-line-v': 'さんじゅうせん たて', 'lines-cross-2': 'せん こうさ', 'lines-cross-3': 'せん こうさ', 'lines-cross-2-diag': 'せん こうさ ななめ', 'lines-cross-3-diag': 'せん こうさ ななめ',
  flower: 'はな', leaf: 'は 葉っぱ はっぱ', building: '会社 かいしゃ', user: 'ひと ユーザー アカウント', shirt: 'ふくしょく 服 ふく シャツ 服飾 ふくしょく ティーシャツ',
  gingham: 'ちぇっく ギンガム 柄 がら 模様 もよう 市松 格子 グレー 服飾',
  houndstooth: 'ちどりごうし ちどり 柄 がら 模様 もよう チェック 服飾',
  necktie: 'ねくたい スーツ 制服 服飾 衣装 いしょう',
  'gown-2': 'ふく ドレス お姫様 おひめさま 服飾 衣装 いしょう',
  sword: 'けん つるぎ ソード 武器 ぶき ファンタジー',
  window: 'まど 部屋 へや 背景 はいけい', curtain: 'かーてん 窓 まど 部屋 へや 背景 はいけい',
  streamer: 'りぼん テープ 紙テープ お祝い おいわい', confetti: 'かみふぶき 花吹雪 お祝い おいわい パーティー',
  glasses: 'めがね 眼鏡 サングラス 服飾',
  box: 'りっぽうたい 箱 はこ 3D', wrench: '工具 こうぐ 修理 しゅうり', hammer: 'とんかち 工具 こうぐ',
  'letter-a': '文字 もじ', 'corner-down-left': 'エンター 決定 けってい 改行 かいぎょう リターン', 'undo-2': 'とりけし アンドゥ 戻す もどす', 'redo-2': 'やりなおし リドゥ 進む すすむ', save: 'ほぞん セーブ', 'folder-open': 'ひらく フォルダ', 'floating-window': 'フローティングウィンドウ 別窓 まど', printer: 'いんさつ プリンター プリント', 'clipboard-paste': 'はりつけ ペースト', search: 'けんさく 探す さがす 虫眼鏡 むしめがね', 'arrow-up': 'うえ やじるし', 'arrow-down': 'した やじるし', 'arrow-left': 'ひだり やじるし 戻る もどる', 'arrow-right': 'みぎ やじるし 進む すすむ', 'arrow-up-down': 'じょうげ うえした やじるし スクロール', 'arrow-left-right': 'さゆう やじるし 入れ替え いれかえ', plus: '足す たす 追加 ついか 新規 しんき +', minus: '引く ひく 減らす へらす -', x: 'ばつ 閉じる とじる 消す けす', play: 'さいせい プレイ', settings: 'せってい 歯車 はぐるま',
  ellipsis: 'そのた 点 てん 三点 さんてん', menu: '三本線 さんぼんせん', 'maximize-2': 'ひろげる 拡大 かくだい 全画面 ぜんがめん', 'minimize-2': 'ちぢめる 縮小 しゅくしょう',
  'mouse-click-left': 'ひだりクリック マウス', 'mouse-click-right': 'みぎクリック マウス', 'mouse-click-middle': 'なかクリック ちゅうクリック マウス ホイール', 'mouse-click-double': 'マウス', 'mouse-click-double-2': 'マウス', mouse: 'クリック ホイール スクロール', pointer: 'ゆび クリック タップ 手 て',
  calendar: '日付 ひづけ 予定 よてい 暦 こよみ スケジュール', clock: 'とけい 時間 じかん 時刻 じこく', timer: 'ストップウォッチ 時間 じかん 計測 けいそく',
  'square-check': 'タスク 完了 かんりょう', 'list-checks': 'リスト チェック ToDo やること 一覧 いちらん', 'clipboard-list': 'リスト タスク 一覧 いちらん', 'clipboard-check': 'すみ 完了 かんりょう タスク', 'mark-sumi': '済み すみ ずみ 完了 かんりょう 終わり おわり はんこ 判子', 'sticky-note': '付箋 ふせん メモ', 'notebook-pen': 'メモ 手帳 てちょう 日記 にっき 書く かく', bookmark: '栞 ブックマーク お気に入り',
  mail: '手紙 てがみ 封筒 ふうとう Gmail', inbox: 'じゅしんばこ メール 受信トレイ', reply: 'へんしん メール 返す かえす', forward: 'てんそう メール', video: 'つうわ カメラ 会議 かいぎ 動画 どうが 録画 ろくが Zoom',
  clap: 'はくしゅ クラップ 手拍子 てびょうし', trumpet: 'トランペット ファンファーレ 音楽', drum: '太鼓 たいこ 楽器', 'drum-burst': '太鼓 たいこ 楽器', 'hand-clap': 'はくしゅ クラップ 手拍子 てびょうし', cymbal: 'シャーン 楽器', 'hi-hat': 'シンバル 楽器', impact: 'しょうげき 爆発 ばくはつ ドスン',
  'video-play': 'どうが ユーチューブ YouTube 再生 さいせい ビデオ', camera: '写真 しゃしん 撮影 さつえい スクショ スクリーンショット', image: 'がぞう 写真 しゃしん 絵 え イラスト', images: 'がぞう 写真 しゃしん 絵 え ギャラリー', pause: 'いちじていし ポーズ 止める とめる', 'circle-stop': 'ていし 止める とめる ストップ', 'skip-back': 'まえへ 前の曲 巻き戻し まきもどし', 'skip-forward': 'つぎへ 次の曲 早送り はやおくり', rope: 'なわ ロープ 紐 ひも 注連縄 しめなわ 柄 模様 もよう ブラシ', repeat: 'くりかえし リピート ループ', shuffle: 'ランダム', 'volume-2': 'おんりょう 音 おと ボリューム スピーカー', 'volume-x': '消音 しょうおん 音 おと ボリューム', mic: '録音 ろくおん 音声 おんせい', music: 'おんがく 音符 おんぷ 曲 きょく ミュージック',
  file: '書類 しょるい', 'file-plus': '新規 しんき 追加 ついか', files: 'ふくすう 書類 しょるい', folder: 'フォルダー', 'folder-plus': 'フォルダー 新規 しんき 追加 ついか', archive: '保管 ほかん 箱 はこ', paperclip: 'てんぷ クリップ', download: '保存 ほぞん 落とす', upload: '上げる 書き出し かきだし 投稿 とうこう',
  'app-window': 'ウィンドウ 窓 まど ソフト', 'external-link': 'がいぶリンク 開く ひらく', monitor: 'PC 画面 がめん ディスプレイ モニター', laptop: 'PC ノートPC MacBook', smartphone: 'スマートフォン 携帯 けいたい iPhone', 'gamepad-2': 'コントローラー', languages: 'ほんやく 言語 げんご 英語 えいご',
  sun: 'たいよう 晴れ はれ 天気 てんき 明るい あかるい', moon: 'つき 夜 よる 睡眠 すいみん ダークモード', smile: 'えがお 顔 かお 絵文字 えもじ スマイル', lightbulb: '閃き 電球 でんきゅう アイデア', info: 'じょうほう インフォ',
  'speed-lines-left': 'りゅうせん ひだり スピード線', 'speed-lines-steps': 'りゅうせん かいだん スピード線', 'crosshatch-upright': 'たてよこ 斜線 格子 こうし', 'lattice-fine': 'こうし こまかい カケアミ 網 あみ', 'lattice-2': 'こうし いのじ カケアミ 網 あみ', 'lattice-2-diag': 'こうし ななめ カケアミ 網 あみ', 'lattice-framed': 'こうし わく グリッド マス目 ますめ 窓 まど', 'checkerboard': 'いちまつ チェック 模様 もよう', 'slant-2': 'しゃせん ななめ せん', 'slant-3': 'しゃせん ななめ せん', 'slant-4': 'しゃせん ななめ せん 雨 あめ', 'lines-v-4': 'たてせん せん ストライプ', 'line-dashed-diag': 'はせん ななめ 点線 てんせん', 'dots-shrinking': 'てん だいちゅうしょう しぶき', 'tone-slant': 'しゃせん ななめ', 'tone-v': 'たてせん ストライプ', 'tone-h': 'よこせん ボーダー', 'bow': 'ちょうむすび 飾り かざり', 'bear': '熊 クマ 動物 どうぶつ ぬいぐるみ', 'petal-flower-upright': 'はな じゅうじ はなびら', 'petal-flower-upright-core': 'はな じゅうじ はなびら しん', 'twinkle': 'きらきら 光 ひかり フラッシュ', 'highlight-chain': 'れんぞくはいらいと 髪 かみ つや 艶 きらめき 光 ひかり',
  'spike-bolt': 'ぎざぎざ いなずま 雷 かみなり 衝撃 しょうげき', 'lines-taper': 'いきおいせん 入り抜き いりぬき 効果線 こうかせん', 'burst-balloon': 'うにふら はれつ ふきだし 吹き出し 叫び さけび とげ', 'notice-lines': 'きづきせん 漫符 まんぷ 驚き おどろき 効果線 こうかせん', 'text-ha': 'かきもじ 擬音 ぎおん 効果音 こうかおん 気づき きづき', 'text-do': 'かきもじ 擬音 ぎおん 効果音 こうかおん どーん', 'zigzag-swoosh': 'はねせん ぎざぎざ 動き うごき', 'drops-pair': 'しずく ふたつ 汗 あせ 水滴 すいてき 涙 なみだ 漫符 まんぷ',
  'balloon-cloud': 'ふきだし 吹き出し もくもく 雲 くも 心の声 こころのこえ', 'balloon-egg': 'ふきだし 吹き出し 卵 たまご まる セリフ せりふ', 'balloon-spiky': 'ふきだし 吹き出し トゲトゲ ギザギザ 叫び さけび 破裂 はれつ', 'hair-strand': 'けたば 髪 かみ', 'hair-strand-fork': 'けたば ふたまた 髪 かみ', 'hair-gloss': 'かみのつや ぎざぎざ 艶 ハイライト はいらいと 天使の輪 てんしのわ',
  'service-discord': 'ディスコード チャット 通話 つうわ', 'service-x': 'エックス ツイッター Twitter ツイート ポスト SNS', 'service-bird': 'とり 小鳥 ことり ツイッター Twitter X エックス ツイート つぶやき SNS', 'service-bluesky': 'ブルースカイ 蝶 ちょう SNS', 'service-instagram': 'インスタグラム インスタ 写真 しゃしん SNS', 'service-tiktok': 'ティックトック 動画 どうが SNS', 'service-line': 'ライン トーク チャット', 'service-twitch': 'ツイッチ トゥイッチ 配信 はいしん', 'service-obs': 'オービーエス OBS Studio 配信 はいしん 録画 ろくが', 'service-spotify': 'スポティファイ 音楽 おんがく', 'service-steam': 'スチーム ゲーム', 'service-dropbox': 'ドロップボックス クラウド 箱 はこ', 'service-clipstudio': 'CLIP STUDIO PAINT クリップスタジオ くりすた', 'service-sai': 'サイ ペイントツールSAI', 'service-ibis': 'アイビスペイント ibisPaint',
  'letter-square-a': 'えー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-b': 'びー 文字 もじ 頭文字 かしらもじ 英字 Blender ブレンダー 3D', 'letter-square-c': 'しー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-d': 'でぃー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-e': 'いー 文字 もじ 頭文字 かしらもじ 英字 Evernote エバーノート', 'letter-square-f': 'えふ 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-g': 'じー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-h': 'えいち 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-i': 'あい 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-j': 'じぇー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-k': 'けー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-l': 'える 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-m': 'えむ 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-n': 'えぬ 文字 もじ 頭文字 かしらもじ 英字 Notion ノーション メモ ノート', 'letter-square-o': 'おー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-p': 'ぴー 文字 もじ 頭文字 かしらもじ 英字 pixiv ピクシブ イラスト 投稿 とうこう', 'letter-square-q': 'きゅー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-r': 'あーる 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-s': 'えす 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-t': 'てぃー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-u': 'ゆー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-v': 'ぶい 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-w': 'だぶりゅー 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-x': 'えっくす 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-y': 'わい 文字 もじ 頭文字 かしらもじ 英字', 'letter-square-z': 'ぜっと 文字 もじ 頭文字 かしらもじ 英字',
};

/** Same text for full and half width, upper and lower case, katakana and hiragana. */
const fold = text => text.normalize('NFKC').toLowerCase()
  .replace(/[\u30a1-\u30f6]/g, c => String.fromCharCode(c.charCodeAt(0) - 0x60));

const VARIANT = /-(filled|half|half-noborder)$/;
const INDEX = new Map(ICON_GROUPS.flatMap(g => g.items).map(({ name, ja }) =>
  [name, fold([ja, name, WORDS[name] ?? WORDS[name.replace(VARIANT, '')] ?? ''].join(' '))]));

/**
 * Names of the icons that match every word of `query`, or null for an empty query (show all).
 * Letters at the end of unfinished Japanese input ("めーr", "音楽s") are left out.
 */
export function searchIcons(query) {
  const words = fold(query).replace(/([\u3005\u3041-\u3096\u30fc\u3400-\u9fff])[a-z]+$/, '$1').split(/\s+/).filter(Boolean);
  if (!words.length) return null;
  return new Set([...INDEX].filter(([, text]) => words.every(w => text.includes(w))).map(([name]) => name));
}

/** Icon names in the word list that are not in the icon set. */
export const unknownIconWords = () => Object.keys(WORDS).filter(name => !INDEX.has(name));
