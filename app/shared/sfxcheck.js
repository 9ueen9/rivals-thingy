/* Skin Swap <-> No Shake sound check, shared by the Skin Swap and No Shake pages (card with #opt-nschk, #ns-sfx, #btn-sfx-check, #btn-sfx-fix) */
(() => {
  const $ = s => document.querySelector(s);
  const esc = s => String(s == null ? '' : s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const ok = async p => { const r = await p; if (r && r.error) throw new Error(r.error); return r; };
  const page = () => document.getElementById('inst-warn') ? 'swapper' : 'noshake';
  const say = m => { try { if (typeof toast === 'function') toast(m); } catch { /* no toast on this page */ } };
  const on = async () => { try { return (await api.getSettings()).nsSfxCheck !== false; } catch { return true; } };
  let HEROES = [];
  function resetBtn() { let b = $('#btn-sfx-reset'); if (!b) { const f = $('#btn-sfx-fix'); if (!f) return null; b = document.createElement('button'); b.id = 'btn-sfx-reset'; b.className = 'btn sm'; b.type = 'button'; b.textContent = 'Reset sounds'; b.title = 'Make the chosen heroes\' montages again with the game\'s own sounds'; b.hidden = true; f.after(b); } return b; }
  async function paint(announce) {
    const box = $('#ns-sfx'), fix = $('#btn-sfx-fix'), chk = $('#btn-sfx-check'), tg = $('#opt-nschk'), rs = resetBtn(); if (!box || !tg) return;
    const enabled = await on(); tg.classList.toggle('on', enabled);
    chk.hidden = !enabled; if (!enabled) { box.innerHTML = ''; fix.hidden = true; rs.hidden = true; return; }
    try {
      const r = await ok(api.sfxState({}));
      const li = e => `<li><b>${esc(e.heroName || e.char)}</b> <span>&larr; ${esc(e.skinName || 'skin ' + e.sfx)}</span></li>`, ul = a => `<ul class="swlist">${a.map(li).join('')}</ul>`;
      const n = (r.entries || []).length, fresh = r.found && r.found.length;
      const msg = { ok: 'Sounds match the Skin Swap choice.', stale: fresh ? 'Skin Swap mods without a recorded sound choice:' + ul(r.found) : `${n} hero${n === 1 ? '' : 'es'} changed since the build:` + ul(r.entries || []),
        unknown: 'Not built here, cannot compare. Fix remakes:' + ul(r.entries || []), none: 'No Skin Swap sound choice recorded.', nomod: 'No No Shake mod installed.' }[r.status] || '';
      box.innerHTML = msg; box.className = 'hint' + (r.status === 'ok' ? ' okc' : r.status === 'stale' || r.status === 'unknown' ? ' warnc' : '');
      HEROES = r.heroes || []; rs.hidden = !(r.status !== 'nomod' && HEROES.length);
      fix.hidden = !((r.status === 'stale' || r.status === 'unknown') && n); fix.dataset.mod = r.mod || '';
      if (announce) say(r.status === 'ok' ? 'Sounds are up to date' : fix.hidden ? 'Nothing to fix' : 'The No Shake sounds need a fix');
    } catch (e) { box.textContent = 'Could not check: ' + e.message; fix.hidden = true; rs.hidden = true; }
  }
  document.addEventListener('click', async e => {
    const t = e.target.closest('#opt-nschk, [data-opt="nsSfxCheck"]');
    if (t) { e.stopPropagation(); const now = await on(); await api.setSettings({ nsSfxCheck: !now }); return paint(); }
    if (e.target.closest('#btn-sfx-check')) return paint(true);
    const rb = e.target.closest('#btn-sfx-reset');
    if (rb && !rb.disabled) {
      const pick = new Set(), onChange = ev => {
        const t = ev.target, q = sel => document.querySelector(sel), all = q('.rs-all'), fr = q('.rs-free'), boxes = [...document.querySelectorAll('.rs-hero')];
        const set = (c, on) => { c.checked = on; on ? pick.add(c.value) : pick.delete(c.value); };
        if (t.closest && t.closest('.rs-all')) { boxes.forEach(c => set(c, all.checked)); if (fr) fr.checked = false; return; }
        if (t.closest && t.closest('.rs-free')) { boxes.forEach(c => set(c, fr.checked && c.dataset.sw !== '1')); if (all) all.checked = false; return; }
        const c = t.closest && t.closest('.rs-hero'); if (!c) return;
        set(c, c.checked); if (fr) fr.checked = false; if (all) all.checked = boxes.every(b => b.checked);
      };
      document.addEventListener('change', onChange, true);
      const html = 'Makes the montages of the heroes you tick again with the game\'s own sounds, in your No Shake mod. Use it for a hero whose old Skin Swap sound is still there. Only those heroes are remade.<label style="display:flex;gap:6px;align-items:center;margin-top:10px;font-weight:600"><input type="checkbox" class="rs-all">Select all</label><label style="display:flex;gap:6px;align-items:center;margin-top:6px"><input type="checkbox" class="rs-free">Select all with no Skin Swap installed</label><div style="max-height:260px;overflow:auto;margin-top:8px;display:grid;grid-template-columns:1fr 1fr;gap:4px 12px">' + HEROES.map(h => `<label style="display:flex;gap:6px;align-items:center"><input type="checkbox" class="rs-hero" value="${esc(h.id)}" data-sw="${h.sw ? 1 : 0}">${esc(h.name)}${h.sw ? ' <span style="opacity:.55;font-size:11px">swap installed</span>' : ''}</label>`).join('') + '</div>';
      const go = await AppModal.confirm('Reset sounds', html, 'Reset', false); document.removeEventListener('change', onChange, true);
      if (!go || !pick.size) { if (go) say('No hero ticked'); return; }
      rb.disabled = true; rb.textContent = '...';
      try { const r = await ok(api.sfxFix({ mod: ($('#btn-sfx-fix') || {}).dataset && $('#btn-sfx-fix').dataset.mod || '', reset: [...pick], log: page() })); say(r.ok ? 'Sounds reset' : (r.failed && r.failed[0] ? r.failed[0].reason : 'Nothing was changed')); }
      catch (err) { say(err.message); }
      finally { rb.disabled = false; rb.textContent = 'Reset sounds'; paint(); }
      return;
    }
    const f = e.target.closest('#btn-sfx-fix'); if (!f || f.disabled) return;
    f.disabled = true; f.textContent = '...';
    try { const r = await ok(api.sfxFix({ mod: f.dataset.mod, log: page() })); say(r.ok ? (r.none ? 'Nothing to fix' : 'Sound effects fixed') : (r.failed && r.failed[0] ? r.failed[0].reason : 'Nothing was changed')); }
    catch (err) { say(err.message); }
    finally { f.disabled = false; f.textContent = 'Fix'; paint(); }
  }, true);
  window.addEventListener('focus', () => paint());
  window.SfxCheck = { paint };
  document.addEventListener('DOMContentLoaded', () => paint());
})();
