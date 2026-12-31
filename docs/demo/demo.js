// デモページの外枠。Patty の画面 (app/index.html) から呼ばれて、メモ・WIP画像・チートシートを出す。
// 入力した文字や画像はこのページの中だけで持ち、どこにも送らない。
(() => {
  const $ = id => document.getElementById(id);
  const inLp = new URLSearchParams(location.search).get('in') === 'lp' && window.parent !== window;
  document.documentElement.classList.toggle('in_lp', inLp);
  const small = Math.min(screen.width, screen.height) < 600 || window.innerWidth < 600;
  document.documentElement.classList.toggle('is_small', small);

  const lang = document.documentElement.lang;
  let slow = 0; // 読み込みが終わらないときに知らせる
  let lcdDone = false, loadingHtml = '';
  let app = null;
  const inside = (v, min, max) => Math.max(min, Math.min(Math.max(min, max), v));

  /** 浮く物は、全体が必ず画面の中に入る所にだけ置く。 */
  const EDGE = 4;
  function moveTo(box, left, top) {
    box.style.left = `${inside(left, EDGE, innerWidth - box.offsetWidth - EDGE)}px`;
    box.style.top = `${inside(top, EDGE, innerHeight - box.offsetHeight - EDGE)}px`;
  }
  /** iPad を回した後やウィンドウを縮めた後に、はみ出した物を中へ戻す。 */
  function bringBack() {
    const wip = $('wip');
    if (wip.style.width) api.sizeWip(wip.offsetWidth || parseFloat(wip.style.width), wip.offsetHeight || parseFloat(wip.style.height));
    for (const box of [$('memo'), ...$('sheets').children]) if (!box.hidden && box.style.left) moveTo(box, box.offsetLeft, box.offsetTop);
  }

  /** つかんで動かす。`grip` を押して動かした分だけ `box` を動かす。動かさずに離したら `tapped`。 */
  function movable(box, grip, tapped = () => {}) {
    let from = null;
    grip.addEventListener('pointerdown', e => {
      if (e.button || (grip !== box && e.target.closest('button'))) return;
      from = { x: e.clientX, y: e.clientY, left: box.offsetLeft, top: box.offsetTop, moved: false, target: e.target, id: e.pointerId };
      grip.setPointerCapture(e.pointerId);
    });
    grip.addEventListener('pointermove', e => {
      if (!from || e.pointerId !== from.id) return;
      const dx = e.clientX - from.x, dy = e.clientY - from.y;
      if (!from.moved && Math.hypot(dx, dy) < 6) return;
      from.moved = true;
      moveTo(box, from.left + dx, from.top + dy);
    });
    const end = e => {
      const was = from;
      from = null;
      if (was && !was.moved && e.type === 'pointerup') tapped(was.target);
    };
    grip.addEventListener('pointerup', end);
    grip.addEventListener('pointercancel', end);
  }

  /** Patty のウィンドウの場所。浮く物はここに重ねて出す。 */
  const appRect = () => $('window').getBoundingClientRect();

  /** WIP画像・ディスプレイ設定を開いている間は、ほかを押せない。 */
  const dialog = open => document.documentElement.classList.toggle('has_dialog', open);

  /** WIP画像の上の段をつかんで動かす。中のページで押されるので、画面の上の位置で測る。 */
  function dragFromInside(box, f) {
    const doc = f.contentDocument;
    let from = null;
    doc.addEventListener('pointerdown', e => {
      if (e.button || !e.target.closest('[data-tauri-drag-region]') || e.target.closest('button, input')) return;
      from = { x: e.screenX, y: e.screenY, left: box.offsetLeft, top: box.offsetTop, id: e.pointerId };
      e.target.setPointerCapture(e.pointerId);
      e.preventDefault();
    });
    doc.addEventListener('pointermove', e => {
      if (!from || e.pointerId !== from.id) return;
      moveTo(box, from.left + e.screenX - from.x, from.top + e.screenY - from.y);
    });
    for (const end of ['pointerup', 'pointercancel']) doc.addEventListener(end, () => { from = null; });
    const css = doc.createElement('style');
    css.textContent = '[data-tauri-drag-region] { touch-action: none; }';
    doc.head.append(css);
  }

  function frame(parent, src) {
    const f = document.createElement('iframe');
    f.src = src;
    parent.append(f);
    return f;
  }

  /** チートシートの右クリック。デモでは「不透明度」と「隠す」だけ。ほかを押すか Esc で閉じる。 */
  function openMenu(e, opacity, setOpacity, hide) {
    e.preventDefault();
    document.querySelector('.demo_menu')?.remove();
    const menu = Object.assign(document.createElement('div'), { className: 'demo_menu' });
    const make = text => {
      const b = Object.assign(document.createElement('button'), { type: 'button', textContent: text });
      b.setAttribute('role', 'menuitem');
      return b;
    };
    const item = make(lang === 'en' ? 'Hide' : '隠す');
    const more = make(lang === 'en' ? 'Opacity' : '不透明度');
    more.className = 'more';
    more.setAttribute('aria-haspopup', 'menu');
    more.setAttribute('aria-expanded', 'false');
    const sub = Object.assign(document.createElement('div'), { className: 'demo_menu demo_menu_sub', hidden: true });
    for (let v = 100; v >= 20; v -= 10) {
      const b = make(`${v}%`);
      b.setAttribute('role', 'menuitemradio');
      b.setAttribute('aria-checked', String(v === Math.round(opacity * 10) * 10));
      b.addEventListener('click', () => { close(); setOpacity(v / 100); });
      sub.append(b);
    }
    for (const m of [menu, sub]) m.setAttribute('role', 'menu');
    const line = document.createElement('hr');
    menu.append(more, line, item, sub);
    const openSub = () => {
      if (!sub.hidden) return;
      sub.hidden = false;
      more.setAttribute('aria-expanded', 'true');
      const r = menu.getBoundingClientRect(), right = r.right + sub.offsetWidth + 2 <= innerWidth;
      sub.style.left = `${right ? r.right + 2 : r.left - sub.offsetWidth - 2}px`;
      sub.style.top = `${inside(r.top, 4, innerHeight - sub.offsetHeight - 4)}px`;
    };
    more.addEventListener('pointerenter', openSub);
    more.addEventListener('click', openSub);
    item.addEventListener('pointerenter', () => { sub.hidden = true; more.setAttribute('aria-expanded', 'false'); });
    document.body.append(menu);
    menu.style.left = `${inside(e.clientX, 4, innerWidth - menu.offsetWidth - 4)}px`;
    menu.style.top = `${inside(e.clientY, 4, innerHeight - menu.offsetHeight - 4)}px`;
    const off = new AbortController();
    const close = () => { menu.remove(); off.abort(); };
    item.addEventListener('click', () => { close(); hide(); });
    addEventListener('pointerdown', p => { if (!menu.contains(p.target)) close(); }, { capture: true, signal: off.signal });
    addEventListener('keydown', k => { if (k.key === 'Escape') { k.stopPropagation(); close(); } }, { capture: true, signal: off.signal });
    addEventListener('blur', close, { signal: off.signal });
    menu.addEventListener('contextmenu', m => m.preventDefault());
    more.focus({ preventScroll: true });
  }

  /** 前面に出すチートシート。絵と押せる場所はアプリが作る。 */
  const sheet = (() => {
    const pictures = new Map(), boxes = new Map();
    const kept = new Map(); // 隠しても、場所・大きさ・不透明度を覚えておく
    let on = false, devices = [], profile = null;
    const level = { size: null, opacity: null };
    function apply(b) {
      if (level.opacity !== null) b.style.opacity = .2 + .8 * level.opacity;
      if (level.size === null) return;
      size(b, 200 + (Math.min(widest(b), appRect().width * .64) - 200) * level.size);
      moveTo(b, b.offsetLeft, b.offsetTop);
    }
    const widest = b => Math.min(innerWidth - 8, (innerHeight - 8) / b.ratio);
    const size = (b, w) => Object.assign(b.style, { width: `${w}px`, height: `${w * b.ratio}px` });
    /** 右下の角。ドラッグで大きさを変える。左上は動かさない。 */
    function corner(b, device) {
      const grip = Object.assign(document.createElement('div'), { className: 'grip' });
      grip.innerHTML = '<svg viewBox="0 0 28 28" aria-hidden="true"><path d="M25 7 7 25M25 14 14 25M25 21 21 25"/></svg>';
      let from = null;
      grip.addEventListener('pointerdown', e => {
        e.stopPropagation();
        if (e.button) return;
        from = { x: e.clientX, y: e.clientY, w: b.offsetWidth, id: e.pointerId };
        grip.setPointerCapture(e.pointerId);
      });
      grip.addEventListener('pointermove', e => {
        if (!from || e.pointerId !== from.id) return;
        const by = Math.max(e.clientX - from.x, (e.clientY - from.y) / b.ratio);
        const most = Math.min(innerWidth - 4 - b.offsetLeft, (innerHeight - 4 - b.offsetTop) / b.ratio);
        size(b, inside(from.w + by, Math.min(200, most), most));
        if (device === 'fm1') level.size = null;
      });
      for (const end of ['pointerup', 'pointercancel']) grip.addEventListener(end, () => { from = null; });
      return grip;
    }
    const view = () => ({ on, devices: [...devices] });
    function draw(device) {
      const p = pictures.get(`${device}\0${profile}`), box = boxes.get(device);
      if (!devices.includes(device) || !p) {
        if (box) kept.set(device, { width: box.offsetWidth, left: box.offsetLeft, top: box.offsetTop, opacity: box.style.opacity });
        box?.remove();
        boxes.delete(device);
        return;
      }
      let b = box;
      const image = new Image();
      image.src = p.url;
      image.alt = lang === 'en' ? 'Cheat sheet' : 'チートシート';
      image.decode().catch(() => {}).then(() => {
        if (!devices.includes(device) || pictures.get(`${device}\0${profile}`) !== p) return;
        if (!b) {
          b = Object.assign(document.createElement('div'), { className: 'demo_sheet' });
          const ratio = image.naturalHeight / image.naturalWidth;
          const a = appRect(), w = Math.min(a.width * .56, 640);
          b.style.cssText = `width:${w}px;height:${w * ratio}px;left:${a.right - w - 16 - boxes.size * 30}px;top:${a.bottom - w * ratio - 16 - boxes.size * 30}px`;
          b.ratio = ratio;
          const own = b, was = kept.get(device);
          own.grip = corner(own, device);
          if (was) {
            size(own, Math.min(was.width, widest(own)));
            Object.assign(own.style, { left: `${was.left}px`, top: `${was.top}px`, opacity: was.opacity });
          }
          movable(own, own, target => { if (target.dataset?.key) app?.fire(profile, target.dataset.key, target.dataset.long === '1'); });
          own.addEventListener('contextmenu', e => openMenu(e, Number(own.style.opacity || 1), v => { own.style.opacity = v; if (device === 'fm1') level.opacity = null; }, () => this_.turn(device, false)));
          boxes.set(device, b);
          $('sheets').append(b);
          if (was) moveTo(own, was.left, was.top);
          if (device === 'fm1') apply(b);
        }
        const pct = v => `${v * 100}%`;
        const place = (el, h) => { Object.assign(el.style, { left: pct(h.x), top: pct(h.y), width: pct(h.w), height: pct(h.h) }); return el; };
        const parts = [image];
        if (p.screen) {
          const lcd = place(Object.assign(new Image(), { className: 'lcd', src: api.lcdPicture ?? '' }), p.screen);
          if (api.lcdPicture) parts.push(lcd);
        }
        for (const h of p.hits) {
          const hit = place(document.createElement('button'), h);
          hit.type = 'button';
          hit.dataset.key = h.key;
          hit.dataset.long = h.half === 'bottom' ? '1' : '0';
          hit.className = h.light ? 'light' : '';
          hit.style.borderRadius = `${h.r * 100}cqw`; // 大きさを変えても角の丸みがそろう
          hit.setAttribute('aria-label', h.key);
          parts.push(hit);
        }
        b.replaceChildren(...parts, b.grip);
      });
    }
    const drawAll = () => { for (const d of new Set([...devices, ...boxes.keys()])) draw(d); };
    const this_ = {
      view,
      turn(device, to) {
        devices = devices.filter(d => d !== device);
        if (to) devices.push(device);
        on = devices.length > 0;
        api.heard['float-state']?.(view());
        drawAll();
      },
      use(next) { profile = next; drawAll(); },
      picture(device, of, png, hits, screen) {
        pictures.set(`${device}\0${of}`, { url: `data:image/png;base64,${png}`, hits, screen });
        if (of === profile) draw(device);
      },
      /** MASTER の「大きさ」「不透明度」。FM-1 のシートだけ。`part`: 0 から 1。出ていなければ出す。 */
      master(what, part) {
        level[what] = part;
        if (!devices.includes('fm1')) { this.turn('fm1', true); return; }
        const b = boxes.get('fm1');
        if (b) apply(b);
      },
      display(url) { for (const i of $('sheets').querySelectorAll('.lcd')) i.src = url; },
    };
    return this_;
  })();

  const api = window.demo = {
    heard: {},
    lcdPicture: null,
    sheet,
    ready(a) {
      app = a;
      shown();
      if (api.lcdPicture) app.showDisplay(api.lcdPicture, Boolean(api.lcdOff));
    },
    /** もう一度試すと消えるのは、アプリと同じ。 */
    memo() {
      const box = $('memo');
      box.hidden = !box.hidden;
      if (box.hidden) return;
      const a = appRect();
      if (!box.style.left) moveTo(box, a.left + 24, a.bottom - 220 - 24);
      else moveTo(box, parseFloat(box.style.left), parseFloat(box.style.top));
      if (matchMedia('(hover: hover)').matches) $('memo-text').focus({ preventScroll: true }); // 指の機器では、触るまでキーボードを出さない
    },
    lcdReady() { lcdDone = true; shown(); },
    /** WIP画像が描き終わった。それまでは読み込み中の絵で隠してある。 */
    wipReady() { $('wip').querySelector('.demo_loading')?.remove(); },
    wip() {
      prepareWip();
      $('wip').hidden = false;
      $('wip').classList.remove('is-early');
      dialog(true);
      $('wip').querySelector('iframe').focus();
    },
    /** WIP画像のウィンドウに使える広さ。 */
    wipRoom: () => ({ w: Math.min(innerWidth - 24, 700), h: innerHeight > innerWidth ? Math.max(520, appRect().height - 16) : Math.min(innerHeight - 24, 680) }),
    sizeWip(w, h) {
      const box = $('wip'), first = !box.style.width;
      const width = Math.min(w, innerWidth - 8), height = Math.min(h, innerHeight - 8);
      Object.assign(box.style, { width: `${width}px`, height: `${height}px` });
      const left = first ? appRect().right - width - 40 : parseFloat(box.style.left);
      const top = first ? appRect().top + (appRect().height - height) / 2 : parseFloat(box.style.top);
      box.style.left = `${inside(left, 4, innerWidth - width - 4)}px`;
      box.style.top = `${inside(top, 4, innerHeight - height - 4)}px`;
    },
    wipClosed() { $('wip').hidden = true; dialog(false); },
    display() { $('display').classList.remove('is-off'); dialog(true); },
    displayClosed() { $('display').classList.add('is-off'); dialog(false); },
    /** MASTER ノブを回した。 */
    master(what, step, turn) {
      if (what === 'size' || what === 'opacity') sheet.master(what, turn / 127);
      else if (what !== 'none') $('display').querySelector('iframe').contentWindow.demoMaster?.(what, step, turn);
    },
    drawn(url, off) {
      if (url === api.lcdPicture && off === api.lcdOff) return;
      api.lcdPicture = url;
      api.lcdOff = off;
      app?.showDisplay(url, off);
      sheet.display(url);
    },
    manual() { window.open(lang === 'en' ? 'https://github.com/smememe/patty/blob/main/README.en.md' : new URL('../manual/', document.baseURI), '_blank', 'noopener'); },
  };

  /** メインの画面と液晶の書体の両方がそろったら見せる。 */
  function shown() {
    if (!app || !lcdDone || !$('loading')) return;
    clearTimeout(slow);
    $('loading').remove();
    setTimeout(prepareWip, 800);
  }

  /** WIP画像は、押される前に裏で読んでおく。押すのが早かったときは、読み込み中の絵を出す。 */
  function prepareWip() {
    const box = $('wip');
    if (box.querySelector('iframe')) return;
    box.classList.add('is-early');
    box.hidden = false;
    api.sizeWip(538, Math.min(680, innerHeight - 24));
    const f = frame(box, `app/wip.html?lang=${lang}`);
    f.addEventListener('load', () => dragFromInside(box, f));
    const wait = Object.assign(document.createElement('div'), { className: 'demo_loading' });
    wait.innerHTML = loadingHtml;
    box.append(wait);
  }

  function fit() {
    const room = $('room'), tall = innerHeight > innerWidth;
    const s = tall ? (room.clientWidth - 32) / 1288 : Math.min((room.clientWidth - (inLp ? 136 : 32)) / 1288, (room.clientHeight - 76) / 808);
    room.style.setProperty('--s', s);
    fitList();
  }

  /** 縦長の画面の一覧: 下の空きに、スクロールなしで収める。説明つき2段 → 名前だけ2段 → 名前だけ1段の順に試し、どれも小さすぎるならカードを出さない。 */
  function fitList() {
    const list = $('list'), cards = list.querySelector('.cards');
    if (!list.offsetParent && getComputedStyle(list).display === 'none') return;
    const css = getComputedStyle(list);
    const wide = list.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight), edge = .92; // 左右に余白を残す
    cards.className = 'cards';
    const top = cards.getBoundingClientRect().top - list.getBoundingClientRect().top + list.scrollTop - list.clientTop;
    const high = list.clientHeight - top - parseFloat(css.paddingBottom);
    for (const [look, least] of [['', .8], ['is_short', .62], ['is_short is_one', .45]]) {
      cards.className = `cards ${look}`;
      list.style.setProperty('--k', 1);
      const k = Math.min(1.25, wide * edge / 1060, high / cards.offsetHeight);
      list.style.setProperty('--k', Math.max(.3, k));
      if (k >= least) return;
    }
    cards.className = 'cards is_none';
  }

  document.addEventListener('DOMContentLoaded', () => {
    if (small) return;
    fit();
    addEventListener('resize', () => { fit(); bringBack(); });
    document.fonts.ready.then(fitList);
    frame($('display'), `app/lcd.html?lang=${lang}`);
    loadingHtml = $('loading').innerHTML;
    slow = setTimeout(() => { $('loading').lastElementChild.textContent = lang === 'en' ? 'Could not load the demo. Please try again.' : '読み込めませんでした。もう一度開いてください'; }, 30000);
    frame($('window'), `app/index.html?lang=${lang}&master`);
    movable($('memo'), document.querySelector('[data-grip]'));
    $('memo-close').addEventListener('click', () => { $('memo').hidden = true; });
    let size = 18;
    $('memo-text').addEventListener('keydown', e => {
      if (!(e.metaKey || e.ctrlKey) || !['=', '+', ';', '-'].includes(e.key)) return;
      e.preventDefault();
      size = inside(Math.round(e.key === '-' ? size / 1.25 : size * 1.25), 12, 110);
      e.target.style.fontSize = `${size}px`;
    });
    if (/Windows/.test(navigator.userAgent)) document.querySelector('[data-pick=menu]')?.parentElement.remove();   // Windows 版に無いアクション
    for (const b of document.querySelectorAll('[data-pick]')) b.addEventListener('click', () => app?.pick(b.dataset.pick));
    const leave = () => { app?.stopSound(); window.parent.postMessage('patty-demo-close', location.origin); };
    if (inLp) {
      $('close').addEventListener('click', leave);
      $('room').addEventListener('click', e => { if (e.target === $('room')) leave(); });
    }
  });
})();
