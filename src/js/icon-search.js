// Finds built-in icons by Japanese words: the name, its reading, and other words people use for it.

import { ICON_GROUPS } from './icon-data.js';

/** icon name -> readings and other words. Katakana and hiragana count as the same, so one is enough. */
const WORDS = {
  square: 'しかく 正方形', circle: 'まる 円', 'dot-filled': 'くろまる てん 中黒', 'dot-outline': 'ちいさいまる てん', 'dot-half': 'ちいさいまる てん', 'dot-half-noborder': 'ちいさいまる てん', triangle: 'さんかく', star: 'ほし スター お気に入り', heart: 'はーと 好き お気に入り', diamond: 'ひしがた ダイヤ', pentagon: 'ごかくけい ごかっけい', hexagon: 'ろっかくけい',
  'message-circle': 'ふきだし まる コメント チャット メッセージ セリフ LINE', 'message-square': 'ふきだし かく コメント チャット メッセージ セリフ', 'message-circle-more': 'ふきだし コメント チャット メッセージ セリフ', 'message-square-more': 'ふきだし コメント チャット メッセージ セリフ',
  pen: 'ぺん 描く かく 書く 編集', 'pen-tool': 'つけペン ベクター パス', pencil: 'えんぴつ 描く かく 書く 編集 下描き したがき', paintbrush: 'ふで 絵筆 ブラシ 塗る ぬる', brush: 'ぶらし ふで 塗る ぬる', 'spray-can': 'エアブラシ', spatter: 'しぶき 飛沫', eraser: 'けしごむ 消す けす', 'paint-bucket': '塗りつぶし ぬりつぶし ベタ', pipette: '色を取る いろ', highlighter: '蛍光ペン けいこうペン', droplet: 'すいさい しずく 水 みず ぼかし', droplets: 'すみ しずく 水 みず', sparkles: 'きらきら AI 飾り かざり', blend: 'いろまぜ 混色 こんしょく', stamp: 'スタンプ はんこ 判子', 'brush-cleaning': 'ごみとり 掃除 そうじ ほうき',
  lasso: 'なげなわ 選択 せんたく', 'lasso-polygon': 'おれせんせんたく 多角形 たかくけい なげなわ 投げ縄 ポリゴン', 'lasso-select': 'なげなわせんたく', 'square-dashed': 'くけいせんたく 四角 範囲 はんい', 'wand-sparkles': 'じどうせんたく 魔法 まほう 杖 つえ', 'mouse-pointer-2': '矢印 やじるし カーソル ポインタ 選択 せんたく', 'spline-pointer': 'せいぎょてん', 'pen-line': 'せんしゅうせい', crop: 'きりぬき トリミング', move: 'いどう 動かす うごかす', scissors: 'はさみ カット 切り取り きりとり 切る きる',
  'zoom-in': 'かくだい ズーム 虫眼鏡 むしめがね', 'zoom-out': 'しゅくしょう ズーム 虫眼鏡 むしめがね', hand: 'てのひら 手のひら ぱー ゆび 指 ポーズ 手 移動 いどう', 'rotate-ccw': 'ひだりにかいてん', 'rotate-cw': 'みぎにかいてん', 'flip-horizontal-2': 'じょうげはんてん', 'flip-vertical-2': 'さゆうはんてん', maximize: 'ぜんたいひょうじ 全画面 ぜんがめん',
  layers: '重ねる かさねる', eye: 'ひょうじ 目 見る みる', 'eye-off': 'ひひょうじ 目 隠す かくす', lock: '鍵 かぎ', 'lock-open': 'ロックかいじょ 鍵 かぎ', copy: 'ふくせい コピー', 'trash-2': 'さくじょ ゴミ箱 ごみばこ 消す けす',
  type: 'もじ テキスト フォント 入力 にゅうりょく', ruler: 'じょうぎ ものさし', grip: 'てん', 'dots-square': 'てん しかく', 'dots-diamond': 'てん ひしがた', 'dots-three': 'てん', link: 'くさり リンク URL', 'align-justify': 'せん', 'gradient-steps': 'グラデ', 'gradient-steps-noborder': 'グラデ わくなし', badge: 'フラッシュ', 'sun-dim': 'てんのわ', 'circle-dashed': 'はせんのまる 点線 てんせん', waves: 'なみ 海 うみ 水 みず', 'brick-wall': '壁 かべ', 'grid-3x3': '格子 こうし マス目 ますめ', slash: 'ちょくせん せん', spline: 'きょくせん せん', 'layout-panel-left': 'こまわく コマ割り こまわり', 'square-split-horizontal': 'わくせんかっと コマ割り こまわり 分割 ぶんかつ', 'focus-lines-edge': 'しゅうちゅうせん', 'focus-lines': 'しゅうちゅうせん', loader: 'しゅうちゅうせん あらい', 'speed-lines': 'りゅうせん スピード線', zap: 'いなずま 雷 かみなり マクロ 電気 でんき', palette: '色 いろ カラー', contrast: 'めいあん コントラスト',
  crosshatch: '斜線', 'crosshatch-sparse': 'あらい 斜線', 'crosshatch-large': '斜線',
  'double-line-h': 'にじゅうせん よこ', 'double-line-v': 'にじゅうせん たて', 'double-line-diag': 'にじゅうせん ななめ', 'triple-line-h': 'さんじゅうせん よこ', 'triple-line-v': 'さんじゅうせん たて', 'triple-line-diag': 'さんじゅうせん ななめ', 'lines-cross-2': 'せん こうさ', 'lines-cross-3': 'せん こうさ', 'lines-cross-2-diag': 'せん こうさ ななめ', 'lines-cross-3-diag': 'せん こうさ ななめ',
  flower: 'はな', 'flower-2': 'はな', sprout: 'め 植物 しょくぶつ', leaf: 'は 葉っぱ はっぱ', trees: 'き 森 もり 植物 しょくぶつ', house: 'いえ ホーム', building: '会社 かいしゃ', 'building-2': 'たてもの 会社 かいしゃ ビル', user: 'ひと ユーザー アカウント', users: 'ひと ふくすう みんな グループ', 'person-standing': 'たちすがた 人 ひと 人物 じんぶつ', shirt: 'ふくしょく 服 ふく シャツ 服飾 ふくしょく ティーシャツ',
  cat: '猫 ネコ 動物 どうぶつ', dog: '犬 イヌ 動物 どうぶつ', 'hand-peace': 'て ちょき ピース ゆび 指 ポーズ', 'hand-fist': 'て ぐー こぶし 拳 ゆび 指 ポーズ',
  'face-displeased': 'ふまん むすっ 怒り おこる 表情 かお 顔', 'thumbs-down': 'ばっど よくない だめ 低評価 ていひょうか 親指 手',
  gingham: 'ちぇっく ギンガム 柄 がら 模様 もよう 市松 格子 グレー 服飾',
  houndstooth: 'ちどりごうし ちどり 柄 がら 模様 もよう チェック 服飾',
  necktie: 'ねくたい スーツ 制服 服飾 衣装 いしょう',
  castle: '城 しろ 西洋 せいよう 建物 たてもの ファンタジー', horse: '馬 ウマ 動物 どうぶつ', gown: 'ふく ドレス お姫様 おひめさま 服飾 衣装 いしょう', 'gown-2': 'ふく ドレス お姫様 おひめさま 服飾 衣装 いしょう', 'gown-3': 'ふく ドレス お姫様 おひめさま 服飾 衣装 いしょう',
  sword: 'けん つるぎ ソード 武器 ぶき ファンタジー', baseball: 'やきゅう ボール 球 スポーツ', 'soccer-ball': 'さっかー ボール 球 スポーツ',
  basketball: 'ばすけっと ボール 球 スポーツ',
  'shield-western': 'たて シールド 防具 ぼうぐ 騎士 きし ファンタジー', door: 'どあ とびら 扉 部屋 へや 背景 はいけい', frill: 'ふりる レース ひだ ブラシ 服飾',
  crown: 'おうかん 王様 おうさま 冠 かんむり クラウン ファンタジー', rope: 'なわ ロープ 紐 ひも 柄 模様 もよう ブラシ',
  'frill-2': 'ふりる レース ひだ ブラシ 服飾', scales: 'うろこ ウロコ ドラゴン 魚 さかな 人魚 柄 模様 もよう ブラシ', dragon: 'どらごん 竜 りゅう 龍 怪物 ファンタジー',
  'magic-wand': 'まほう つえ ステッキ ファンタジー', potion: 'くすり びん ポーション 瓶 フラスコ ファンタジー', candelabra: 'しょくだい ろうそく 蝋燭 キャンドル 火 ファンタジー',
  window: 'まど 部屋 へや 背景 はいけい', curtain: 'かーてん 窓 まど 部屋 へや 背景 はいけい',
  streamer: 'りぼん テープ 紙テープ お祝い おいわい', confetti: 'かみふぶき 花吹雪 お祝い おいわい パーティー',
  glasses: 'めがね 眼鏡 サングラス 服飾',
  'shirt-collar': 'ふく えり ワイシャツ ブラウス 服飾 衣装 いしょう', 'sailor-uniform': 'ふく せいふく 制服 学生 がくせい 服飾 衣装 いしょう',
  dress: 'ふく ドレス 服飾 衣装 いしょう', skirt: 'ふく 服飾 衣装 いしょう', trousers: 'ふく パンツ 服飾 衣装 いしょう',
  kimono: 'ふく きもの 和服 わふく 浴衣 ゆかた 服飾 衣装 いしょう', hat: 'ぼうし スポーツ帽 野球帽 やきゅうぼう 服飾 衣装 いしょう', sneaker: 'くつ スニーカー シューズ 服飾 衣装 いしょう', mountain: 'しぜんふうけい 山 やま 背景 はいけい',
 
  box: 'りっぽうたい 箱 はこ 3D', 'rotate-3d': 'かいてん', 'move-3d': 'いどう', 'axis-3d': 'じく', wrench: '工具 こうぐ 修理 しゅうり', hammer: 'とんかち 工具 こうぐ', 'lamp-desk': 'ランプ 電気 でんき スタンド', film: 'フィルム 映画 えいが 動画 どうが アニメ',
  'letter-a': '文字 もじ', 'corner-down-left': 'エンター 決定 けってい 改行 かいぎょう リターン', 'undo-2': 'とりけし アンドゥ 戻す もどす', 'redo-2': 'やりなおし リドゥ 進む すすむ', save: 'ほぞん セーブ', 'folder-open': 'ひらく フォルダ', 'floating-window': 'フローティングウィンドウ 別窓 まど', printer: 'いんさつ プリンター プリント', 'clipboard-paste': 'はりつけ ペースト', search: 'けんさく 探す さがす 虫眼鏡 むしめがね', 'arrow-up': 'うえ やじるし', 'arrow-down': 'した やじるし', 'arrow-left': 'ひだり やじるし 戻る もどる', 'arrow-right': 'みぎ やじるし 進む すすむ', 'arrow-up-down': 'じょうげ うえした やじるし スクロール', 'arrow-left-right': 'さゆう やじるし 入れ替え いれかえ', 'toggle-left': 'スイッチ 切り替え きりかえ', 'toggle-right': 'スイッチ 切り替え きりかえ', plus: '足す たす 追加 ついか 新規 しんき +', minus: '引く ひく 減らす へらす -', check: '確認 かくにん OK', x: 'ばつ 閉じる とじる 消す けす', play: 'さいせい プレイ', settings: 'せってい 歯車 はぐるま',
  'chevron-up': 'やま うえ やじるし', 'chevron-down': 'やま した やじるし', 'chevron-left': 'やま ひだり やじるし 戻る もどる', 'chevron-right': 'やま みぎ やじるし 進む すすむ', ellipsis: 'そのた 点 てん 三点 さんてん', menu: '三本線 さんぼんせん', 'maximize-2': 'ひろげる 拡大 かくだい 全画面 ぜんがめん', 'minimize-2': 'ちぢめる 縮小 しゅくしょう',
  'mouse-click-left': 'ひだりクリック マウス', 'mouse-click-right': 'みぎクリック マウス', 'mouse-click-middle': 'なかクリック ちゅうクリック マウス ホイール', 'mouse-click-double': 'マウス', mouse: 'クリック ホイール スクロール', pointer: 'ゆび クリック タップ 手 て',
  calendar: '日付 ひづけ 予定 よてい 暦 こよみ スケジュール', 'calendar-days': 'ひづけ 予定 よてい 暦 こよみ スケジュール 今日 きょう', 'calendar-check': 'よてい カレンダー 日付 ひづけ スケジュール', clock: 'とけい 時間 じかん 時刻 じこく', 'alarm-clock': 'めざまし アラーム 時計 とけい 時間 じかん', timer: 'ストップウォッチ 時間 じかん 計測 けいそく', hourglass: 'すなどけい 時間 じかん 待つ まつ', history: 'りれき 時計 とけい 戻す もどす',
  'square-check': 'タスク 完了 かんりょう', 'circle-check': 'かんりょう チェック タスク 済み すみ OK', 'list-checks': 'リスト チェック ToDo やること 一覧 いちらん', 'list-todo': 'ToDo タスク チェック 一覧 いちらん', 'square-kanban': 'ボード タスク', 'clipboard-list': 'リスト タスク 一覧 いちらん', 'clipboard-check': 'すみ 完了 かんりょう タスク', 'sticky-note': '付箋 ふせん メモ', 'notebook-pen': 'メモ 手帳 てちょう 日記 にっき 書く かく', target: 'もくひょう 的 まと ゴール', flag: 'はた フラグ 目印 めじるし', pin: '固定 こてい 画びょう がびょう', bookmark: '栞 ブックマーク お気に入り', tag: '札 ふだ ラベル 値段 ねだん', briefcase: 'しごと かばん 鞄 ビジネス', calculator: 'でんたく 計算 けいさん', 'chart-column': '棒グラフ ぼうグラフ 統計 とうけい', 'chart-line': '折れ線 おれせん せん 統計 とうけい', table: 'ひょう テーブル エクセル スプレッドシート', presentation: 'スライド 発表 はっぴょう', receipt: 'りょうしゅうしょ レシート 請求書 せいきゅうしょ 経理 けいり',
  mail: '手紙 てがみ 封筒 ふうとう Gmail', send: 'そうしん 送る おくる メール 紙飛行機 かみひこうき', inbox: 'じゅしんばこ メール 受信トレイ', reply: 'へんしん メール 返す かえす', forward: 'てんそう メール', phone: 'でんわ 通話 つうわ', 'at-sign': 'メール @', bell: 'つうち ベル 鈴 すず お知らせ おしらせ', contact: 'れんらくさき 電話帳 でんわちょう 名刺 めいし', video: 'つうわ カメラ 会議 かいぎ 動画 どうが 録画 ろくが Zoom', megaphone: 'おしらせ メガホン 告知 こくち 宣伝 せんでん', 'share-2': 'きょうゆう シェア',
  clap: 'はくしゅ クラップ 手拍子 てびょうし', note: 'おんぷ 音楽 おんがく 曲 きょく', trumpet: 'トランペット ファンファーレ 音楽', drum: '太鼓 たいこ 楽器', 'drum-burst': '太鼓 たいこ 楽器', 'hand-clap': 'はくしゅ クラップ 手拍子 てびょうし', cymbal: 'シャーン 楽器', 'hi-hat': 'シンバル 楽器', impact: 'しょうげき 爆発 ばくはつ ドスン', 'piano-keys': 'けんばん ピアノ 楽器',
  'video-play': 'どうが ユーチューブ YouTube 再生 さいせい ビデオ', tv: 'TV 画面 がめん 動画 どうが', clapperboard: '映画 えいが 撮影 さつえい 動画 どうが', camera: '写真 しゃしん 撮影 さつえい スクショ スクリーンショット', image: 'がぞう 写真 しゃしん 絵 え イラスト', images: 'がぞう 写真 しゃしん 絵 え ギャラリー', pause: 'いちじていし ポーズ 止める とめる', 'circle-stop': 'ていし 止める とめる ストップ', 'skip-back': 'まえへ 前の曲 巻き戻し まきもどし', 'skip-forward': 'つぎへ 次の曲 早送り はやおくり', repeat: 'くりかえし リピート ループ', shuffle: 'ランダム', 'volume-2': 'おんりょう 音 おと ボリューム スピーカー', 'volume-x': '消音 しょうおん 音 おと ボリューム', mic: '録音 ろくおん 音声 おんせい', headphones: 'イヤホン 音楽 おんがく', music: 'おんがく 音符 おんぷ 曲 きょく ミュージック', podcast: 'ラジオ 配信 はいしん',
  file: '書類 しょるい', 'file-text': 'ぶんしょ 書類 しょるい ファイル テキスト 原稿 げんこう', 'file-plus': '新規 しんき 追加 ついか', files: 'ふくすう 書類 しょるい', folder: 'フォルダー', 'folder-plus': 'フォルダー 新規 しんき 追加 ついか', archive: '保管 ほかん 箱 はこ', paperclip: 'てんぷ クリップ', download: '保存 ほぞん 落とす', upload: '上げる 書き出し かきだし 投稿 とうこう', cloud: '雲 くも 天気 てんき Dropbox', 'hard-drive': 'HDD SSD ドライブ バックアップ', 'book-open': 'ほん 読む よむ 読書 どくしょ 漫画 まんが',
  globe: '地球 ちきゅう インターネット ブラウザ サイト Web', 'app-window': 'ウィンドウ 窓 まど ソフト', 'external-link': 'がいぶリンク 開く ひらく', 'refresh-cw': 'こうしん 再読み込み さいよみこみ リロード 同期 どうき', rss: 'フィード 購読 こうどく', monitor: 'PC 画面 がめん ディスプレイ モニター', laptop: 'PC ノートPC MacBook', smartphone: 'スマートフォン 携帯 けいたい iPhone', tablet: 'iPad 液タブ えきタブ', keyboard: '入力 にゅうりょく', 'gamepad-2': 'コントローラー', wifi: 'ワイファイ 無線 むせん 電波 でんぱ ネット', bluetooth: 'ブルートゥース 無線 むせん', battery: 'でんち バッテリー 充電 じゅうでん', power: 'でんげん 終了 しゅうりょう シャットダウン', 'log-out': '終了 しゅうりょう 出る でる', key: 'かぎ パスワード', shield: 'たて 安全 あんぜん セキュリティ', terminal: 'コマンド 黒い画面', code: 'プログラム 開発 かいはつ', bot: 'AI Claude ChatGPT', languages: 'ほんやく 言語 げんご 英語 えいご',
  'shopping-cart': 'かいもの カート ショッピング 通販 つうはん Amazon', 'credit-card': 'クレジットカード 支払い しはらい', coins: 'おかね コイン 硬貨 こうか 売上 うりあげ', package: 'にもつ 箱 はこ 宅配 たくはい', truck: 'はいそう トラック 宅配 たくはい 配達 はいたつ', 'map-pin': 'ばしょ 地図 ちず マップ 現在地 げんざいち', gift: '贈り物 おくりもの', coffee: '休憩 きゅうけい カフェ お茶 おちゃ 飲み物 のみもの', utensils: 'しょくじ ご飯 ごはん フォーク ナイフ レストラン', sun: 'たいよう 晴れ はれ 天気 てんき 明るい あかるい', moon: 'つき 夜 よる 睡眠 すいみん ダークモード', smile: 'えがお 顔 かお 絵文字 えもじ スマイル', 'thumbs-up': 'グッド 高評価 こうひょうか 親指 おやゆび', lightbulb: '閃き 電球 でんきゅう アイデア', 'circle-question-mark': '質問 しつもん はてな ？', info: 'じょうほう インフォ', 'triangle-alert': 'ちゅうい 警告 けいこく 危険 きけん ！',
  'speed-lines-left': 'りゅうせん ひだり スピード線', 'speed-lines-top': 'りゅうせん うえ スピード線', 'speed-lines-right': 'りゅうせん みぎ スピード線', 'speed-lines-bottom': 'りゅうせん した スピード線', 'speed-lines-steps': 'りゅうせん かいだん スピード線', 'crosshatch-upright': 'たてよこ 斜線 格子 こうし', 'lattice-fine': 'こうし こまかい カケアミ 網 あみ', 'lattice-2': 'こうし いのじ カケアミ 網 あみ', 'lattice-2-diag': 'こうし ななめ カケアミ 網 あみ', 'lattice-framed': 'こうし わく グリッド マス目 ますめ 窓 まど', 'checkerboard': 'いちまつ チェック 模様 もよう', 'slant-2': 'しゃせん ななめ せん', 'slant-3': 'しゃせん ななめ せん', 'slant-4': 'しゃせん ななめ せん 雨 あめ', 'lines-v-4': 'たてせん せん ストライプ', 'lines-h-4': 'よこせん せん ボーダー', 'line-dashed-diag': 'はせん ななめ 点線 てんせん', 'scallop-diag': 'なみなみ 波線 なみせん ななめ レース 雲 くも', 'scallop-diag-2': 'なみなみ 波線 なみせん ななめ レース 雲 くも', 'scallop-h': 'なみなみ 波線 なみせん よこ レース 雲 くも', 'dots-shrinking': 'てん だいちゅうしょう しぶき', 'dotted-disc': 'てんでかこんだまる レース コースター', 'dotted-disc-small': 'てんでかこんだまる ちいさい レース', 'tone-slant': 'しゃせん ななめ', 'tone-v': 'たてせん ストライプ', 'tone-h': 'よこせん ボーダー', 'split-bottom': 'ぬりわけ した はんぶん 半分', 'split-top': 'ぬりわけ うえ はんぶん 半分', 'split-left': 'ぬりわけ ひだり はんぶん 半分', 'split-right': 'ぬりわけ みぎ はんぶん 半分', 'border-thin-top': 'うえがほそい 帯 おび トーン しま', 'border-thin-bottom': 'したがほそい 帯 おび トーン しま', 'border-thin-left': 'ひだりがほそい 帯 おび トーン しま ストライプ', 'border-thin-right': 'みぎがほそい 帯 おび トーン しま ストライプ', 'border-tone-h': 'よこ 帯 おび しま模様 しまもよう', 'border-tone-v': 'たて 帯 おび しま模様 しまもよう ストライプ', 'bow': 'ちょうむすび 飾り かざり', 'bear': '熊 クマ 動物 どうぶつ ぬいぐるみ', 'petal-flower': 'はな はなびら', 'petal-flower-core': 'はな はなびら しん', 'petal-flower-upright': 'はな じゅうじ はなびら', 'petal-flower-upright-core': 'はな じゅうじ はなびら しん', 'twinkle': 'きらきら 光 ひかり フラッシュ', 'twinkle-dots': 'きらきら てん 光 ひかり フラッシュ', 'highlight': '髪 かみ つや 艶 きらめき 光 ひかり', 'highlight-chain': 'れんぞくはいらいと 髪 かみ つや 艶 きらめき 光 ひかり', 'star-soft': 'ほし まるい スター', 'circle-pair': 'まる ふたつ 円', 'circle-pair-half': 'まる ふたつ 円', 'circle-pair-filled': 'まる ふたつ 円', 'circle-pair-half-noborder': 'まる ふたつ 円', 'square-pair': 'しかく ふたつ', 'square-pair-half': 'しかく ふたつ', 'square-pair-filled': 'しかく ふたつ', 'square-pair-half-noborder': 'しかく ふたつ', 'triangle-pair': 'さんかく ふたつ', 'triangle-pair-half': 'さんかく ふたつ', 'triangle-pair-filled': 'さんかく ふたつ', 'triangle-pair-half-noborder': 'さんかく ふたつ', 'star-pair': 'ほし ふたつ スター きらきら', 'star-pair-half': 'ほし ふたつ スター きらきら', 'star-pair-filled': 'ほし ふたつ スター きらきら', 'star-pair-half-noborder': 'ほし ふたつ スター きらきら',
  'spike-arc': 'ぎざぎざ はんぶん とげ 衝撃 しょうげき', 'spike-bolt': 'ぎざぎざ いなずま 雷 かみなり 衝撃 しょうげき', 'lines-taper': 'いきおいせん 入り抜き いりぬき 効果線 こうかせん', 'burst-balloon': 'うにふら はれつ ふきだし 吹き出し 叫び さけび とげ', 'notice-lines': 'きづきせん 漫符 まんぷ 驚き おどろき 効果線 こうかせん', 'text-ha': 'かきもじ 擬音 ぎおん 効果音 こうかおん 気づき きづき', 'text-do': 'かきもじ 擬音 ぎおん 効果音 こうかおん どーん', 'zigzag-swoosh': 'はねせん ぎざぎざ 動き うごき', 'drops-pair': 'しずく ふたつ 汗 あせ 水滴 すいてき 涙 なみだ 漫符 まんぷ',
  'balloon-cloud': 'ふきだし 吹き出し もくもく 雲 くも 心の声 こころのこえ', 'balloon-egg': 'ふきだし 吹き出し 卵 たまご まる セリフ せりふ', 'balloon-notched': 'ふきだし 吹き出し かくをおとしたかたち しかく 八角形 はっかくけい ナレーション', 'balloon-spiky': 'ふきだし 吹き出し トゲトゲ ギザギザ 叫び さけび 破裂 はれつ', 'hair-strand': 'けたば 髪 かみ', 'hair-strand-fork': 'けたば ふたまた 髪 かみ', 'hair-bangs': 'まえがみ 髪 かみ 頭 あたま ヘア', 'hair-gloss': 'かみのつや ぎざぎざ 艶 ハイライト はいらいと 天使の輪 てんしのわ',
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
