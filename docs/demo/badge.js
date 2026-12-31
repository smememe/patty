// 丸を押すと、LP の上にデモを浮かせる。閉じるとデモごと捨てるので、入れた文や画像は残らない。新しいタブで開く操作はそのまま通す。
(() => {
  const badge = document.querySelector('.demo_badge');
  let box = null;
  const close = () => {
    if (!box) return;
    box.remove();
    box = null;
    document.documentElement.style.overflow = '';
    badge.focus({ preventScroll: true });
  };
  badge.addEventListener('click', e => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
    e.preventDefault();
    if (box) return;
    box = Object.assign(document.createElement('div'), { className: 'demo_float' });
    box.append(Object.assign(document.createElement('iframe'), { src: 'demo/?in=lp', title: badge.getAttribute('aria-label') }));
    document.body.append(box);
    document.documentElement.style.overflow = 'hidden';
    box.firstChild.focus();
  });
  addEventListener('message', e => {
    if (e.origin === location.origin && e.source === box?.firstChild.contentWindow && e.data === 'patty-demo-close') close();
  });
  addEventListener('keydown', e => { if (e.key === 'Escape') close(); });
})();
