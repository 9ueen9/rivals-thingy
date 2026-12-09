'use strict';
/**
 * Reorder a vertical list by dragging, or with Alt+Up / Alt+Down on a row.
 * Pointer events (not HTML drag and drop): the dragged row follows the pointer, the rows it passes move aside,
 * Esc cancels, a press that moves less than 4px is still a click.
 *   Sortable.attach(container, { item: '.row', handle: '.grip' /* optional, default the whole row *\/, onMove: (from, to, byKey) => {} })
 * Listeners sit on the container, so the list can be re-drawn freely.
 */
window.Sortable = (() => {
  const THRESHOLD = 4;
  function attach(box, opt) {
    let press = null, swallow = false;
    const rows = () => [...box.querySelectorAll(opt.item)];
    const clear = () => { for (const r of rows()) { r.style.transform = ''; r.style.transition = ''; r.style.position = ''; r.style.zIndex = ''; r.classList.remove('sorting'); } };
    const cancel = () => { if (press) { try { press.handle.releasePointerCapture(press.id); } catch {} } press = null; clear(); window.removeEventListener('keydown', onEsc, true); };
    function onEsc(e) { if (e.key === 'Escape' && press) { e.preventDefault(); e.stopPropagation(); swallow = press.started; if (swallow) setTimeout(() => { swallow = false; }, 0); cancel(); } }
    box.addEventListener('pointerdown', e => {
      if (e.button !== 0) return;
      const row = e.target.closest(opt.item); if (!row || !box.contains(row)) return;
      const handle = opt.handle ? e.target.closest(opt.handle) : row; if (!handle || !row.contains(handle)) return;
      if (e.target.closest('input, select, textarea') || (opt.handle && e.target.closest('.utog'))) return;
      const list = rows(); if (list.length < 2) return;
      swallow = false;
      press = { id: e.pointerId, handle, row, index: list.indexOf(row), startY: e.clientY, rects: list.map(r => r.getBoundingClientRect()), started: false, to: list.indexOf(row), list };
      try { handle.setPointerCapture(e.pointerId); } catch {}
      window.addEventListener('keydown', onEsc, true);
    });
    box.addEventListener('pointermove', e => {
      if (!press || press.id !== e.pointerId) return;
      const moved = e.clientY - press.startY; if (!press.started && Math.abs(moved) < THRESHOLD) return;
      press.started = true;
      const { rects, index, list } = press, own = rects[index];
      const dy = Math.max(rects[0].top - own.top, Math.min(rects[rects.length - 1].bottom - own.bottom, moved));
      const centre = own.top + own.height / 2 + dy;
      press.to = rects.filter((r, i) => i !== index && r.top + r.height / 2 <= centre + 0.5).length;
      const size = rects.length > 1 ? rects[1].top - rects[0].top : own.height;
      list.forEach((r, i) => {
        if (i === index) { r.style.transform = `translateY(${dy}px)`; r.style.position = 'relative'; r.style.zIndex = 10; r.style.transition = 'none'; r.classList.add('sorting'); return; }
        const shift = index < press.to && i > index && i <= press.to ? -size : index > press.to && i >= press.to && i < index ? size : 0;
        r.style.transition = 'transform 150ms ease'; r.style.transform = `translateY(${shift}px)`;
      });
    });
    const finish = e => {
      if (!press || press.id !== e.pointerId) return;
      const p = press; cancel();
      if (!p.started) return;
      swallow = true; setTimeout(() => { swallow = false; }, 0);   // the click that ends a drag comes right after pointerup; a later one is a real click
      if (p.to !== p.index) opt.onMove(p.index, p.to, false);
    };
    box.addEventListener('pointerup', finish);
    box.addEventListener('pointercancel', () => cancel());
    box.addEventListener('lostpointercapture', () => { if (press && !press.started) press = null; });
    box.addEventListener('click', e => { if (!swallow) return; swallow = false; e.preventDefault(); e.stopPropagation(); }, true);
    box.addEventListener('keydown', e => {
      if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
      const row = e.target.closest(opt.item); if (!row) return;
      const list = rows(), i = list.indexOf(row), to = i + (e.key === 'ArrowUp' ? -1 : 1);
      if (to < 0 || to >= list.length) return;
      e.preventDefault(); opt.onMove(i, to, true);
    });
  }
  return { attach };
})();
