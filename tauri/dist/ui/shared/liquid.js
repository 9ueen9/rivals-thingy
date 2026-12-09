/* Glass refraction (experimental, Settings > Theme). Bends what is behind a card near its rim.
   Everything here is created only while the switch is ON and the theme is a glass theme; switching it off removes every filter,
   observer and inline style again, so OFF costs nothing. Only cards of a modest size get it (the log, sidebar and big stage are left alone). */
(() => {
  const SEL = '.card,.rc,.ucard,.fc', MAXAREA = 260000, NS = 'http://www.w3.org/2000/svg';
  let on = false, svg = null, ro = null, mo = null, queued = false;
  const made = new Set();

  function map(w, h, r, bw) {
    const c = document.createElement('canvas'); c.width = w; c.height = h;
    const x = c.getContext('2d'), im = x.createImageData(w, h), d = im.data;
    for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
      const px = Math.abs(i + .5 - w / 2) - (w / 2 - r), py = Math.abs(j + .5 - h / 2) - (h / 2 - r);
      const ox = Math.max(px, 0), oy = Math.max(py, 0), depth = -(Math.hypot(ox, oy) + Math.min(Math.max(px, py), 0) - r);
      let f = 0; if (depth >= 0 && depth < bw) { const t = 1 - depth / bw; f = t * t; }
      let nx = 0, ny = 0;
      if (f) { if (ox > 0 || oy > 0) { const L = Math.hypot(ox, oy) || 1; nx = Math.sign(i + .5 - w / 2) * ox / L; ny = Math.sign(j + .5 - h / 2) * oy / L; } else if (px > py) nx = Math.sign(i + .5 - w / 2); else ny = Math.sign(j + .5 - h / 2); }
      const o = (j * w + i) * 4; d[o] = 128 + nx * f * 127; d[o + 1] = 128 + ny * f * 127; d[o + 2] = 128; d[o + 3] = 255;
    }
    x.putImageData(im, 0, 0); return c.toDataURL();
  }
  function filterFor(w, h) {
    const id = 'mrlg-' + w + 'x' + h;
    if (!made.has(id)) {
      made.add(id);
      svg.firstChild.insertAdjacentHTML('beforeend', `<filter id="${id}" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB"><feImage href="${map(w, h, 20, 30)}" x="0" y="0" width="${w}" height="${h}" preserveAspectRatio="none" result="m"/><feDisplacementMap in="SourceGraphic" in2="m" scale="56" xChannelSelector="R" yChannelSelector="G"/></filter>`);
    }
    return id;
  }
  function apply(el) {
    if (!on) return;
    const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight);
    if (w < 60 || h < 40 || w * h > MAXAREA) { clear(el); return; }
    if (el.dataset.lg === w + 'x' + h) return;
    el.dataset.lg = w + 'x' + h;
    el.style.setProperty('backdrop-filter', `url(#${filterFor(w, h)}) blur(5px) saturate(1.7) brightness(1.05)`, 'important');
  }
  function clear(el) { delete el.dataset.lg; el.style.removeProperty('backdrop-filter'); }
  function scan() { queued = false; if (!on) return; document.querySelectorAll(SEL).forEach(el => { if (!el.dataset.lgw) { el.dataset.lgw = '1'; ro.observe(el); } apply(el); }); }
  const later = () => { if (queued) return; queued = true; requestAnimationFrame(scan); };

  function enable() {
    if (on) return; on = true;
    svg = document.createElementNS(NS, 'svg'); svg.setAttribute('width', '0'); svg.setAttribute('height', '0'); svg.style.cssText = 'position:absolute;pointer-events:none'; svg.appendChild(document.createElementNS(NS, 'defs')); document.body.appendChild(svg);
    ro = new ResizeObserver(es => { for (const e of es) apply(e.target); });
    mo = new MutationObserver(later); mo.observe(document.body, { childList: true, subtree: true });
    scan();
  }
  function disable() {
    if (!on) return; on = false;
    try { mo.disconnect(); ro.disconnect(); } catch (e) { /* ignore */ }
    document.querySelectorAll('[data-lgw]').forEach(el => { delete el.dataset.lgw; clear(el); });
    if (svg) svg.remove(); svg = null; ro = mo = null; made.clear();
  }
  function sync(s) {
    const t = window.Themes && s ? window.Themes.get(s.theme) : null;
    (s && s.refraction && t && t.liquid && !t.cards) ? enable() : disable();
  }
  function start() { try { window.api.getSettings().then(sync); window.api.onSettings(() => window.api.getSettings().then(sync)); } catch (e) { /* no api */ } }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
})();
