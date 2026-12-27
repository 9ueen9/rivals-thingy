'use strict';
// Bundle: several IoStore mods merged into one mod in ~mods. The list, the build and the check against the game are done by the app (channels bd:*).
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const S = { st: null, busy: false, log: [], check: null, checking: false };
const UP = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 15l6-6 6 6"/></svg>';
const DOWN = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg>';
const CLOSE = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';

function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
const fail = e => toast(String(e && e.message || e).replace(/^Error invoking remote method '[^']*': (Error: )?/, ''), 5200);
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}
const kb = n => (n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB');
const when = ms => { try { return new Date(ms).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' }); } catch { return ''; } };
const plural = (n, w) => `${n} ${w}${n === 1 ? '' : 's'}`;

async function load() {
  try { S.st = await api.state(); } catch (e) { S.st = { error: String(e.message || e) }; }
  render();
}
const take = async p => { try { const r = await p; if (r && r.error) throw new Error(r.error); if (r && r.mods) S.st = r; if (r && r.skipped && r.skipped.length) toast(r.skipped.join('\n'), 6000); } catch (e) { fail(e); } render(); };

function modsCard(st) {
  const ms = st.mods || [];
  const rows = ms.map((m, i) => `<div class="mrow">
      <span class="nm" title="${esc(m.label)}">${esc(m.label)}</span>
      ${m.missing ? `<span class="tag bad">${m.src === 'file' ? 'file gone' : 'not in ~mods'}</span>` : m.error ? `<span class="tag bad" title="${esc(m.error)}">cannot be read</span>` : `<span class="meta">${plural(m.files, 'package')}</span>`}
      ${m.loose ? `<span class="tag warn" title="Loose files (INI and the like) cannot go into the bundle, so this mod stays on">${plural(m.loose, 'loose file')}</span>` : ''}
      ${m.src === 'mods' && !m.missing && !m.enabled ? '<span class="tag">switched off</span>' : ''}
      <span class="ord"><button class="ibtn" data-up="${esc(m.id)}" title="Load earlier" ${i === 0 || S.busy ? 'disabled' : ''}>${UP}</button><button class="ibtn" data-down="${esc(m.id)}" title="Load later" ${i === ms.length - 1 || S.busy ? 'disabled' : ''}>${DOWN}</button><button class="ibtn" data-rm="${esc(m.id)}" title="Remove from the bundle" ${S.busy ? 'disabled' : ''}>${CLOSE}</button></span></div>`).join('');
  return `<section class="ucard"><h2>Mods in the bundle <span class="hint">the last one wins where two hold the same file</span></h2>${rows || '<div class="empty">Add two or more mods from the list below.</div>'}</section>`;
}
function installedCard(st) {
  const list = (st.installed || []).filter(m => !m.inBundle);
  const rows = list.map(m => `<div class="mrow"><span class="nm" title="${esc(m.name)}">${esc(m.name)}</span><span class="meta">${kb(m.size)}</span>${m.enabled ? '' : '<span class="tag">switched off</span>'}<button class="btn sm" data-add="${esc(m.name)}" ${S.busy ? 'disabled' : ''}>Add</button></div>`).join('');
  return `<section class="ucard"><h2>Mods in ~mods <button class="btn sm" data-files ${S.busy ? 'disabled' : ''}>Add files...</button></h2>${rows || '<div class="empty">Every IoStore mod in ~mods is already in the bundle.</div>'}</section>`;
}
function overlapCard(st) {
  const o = st.overlaps || []; if (!o.length) return '';
  const rows = o.map(x => `<div class="orow"><b title="${esc(x.asset)}">${esc(x.short)}</b><span class="who">${esc(x.mods.join(', '))}. ${esc(x.winner)} wins</span>${x.note ? `<div class="note">${esc(x.note)}</div>` : ''}</div>`).join('');
  return `<section class="ucard"><h2>Files in more than one mod <span class="hint">${plural(o.length, 'file')}</span></h2>${rows}</section>`;
}
function buildCard(st) {
  const n = (st.mods || []).length, bad = (st.mods || []).some(m => m.missing || m.error), b = st.built;
  const status = st.exists ? `<span class="stat ok">${esc(st.file)} is in ~mods${b && b.at ? `, built ${esc(when(b.at))} from ${plural((b.mods || []).length, 'mod')}` : ''}</span>` : `<span class="stat muted">Will be saved as ${esc(st.file)}</span>`;
  return `<section class="ucard"><h2>Bundle</h2><div class="build">
    <div class="frow"><span>Name</span><input class="input" id="bname" value="${esc(st.name)}" maxlength="40" ${S.busy ? 'disabled' : ''}></div>
    <div class="frow"><span>Switch the mods in it off afterwards <span class="d">&nbsp;so the game does not load every file twice</span></span><button class="utog ${st.off ? 'on' : ''}" data-off role="switch" aria-checked="${!!st.off}" ${S.busy ? 'disabled' : ''}></button></div>
    <div class="frow">${status}<span class="btns">${st.exists ? `<button class="btn danger" data-unbundle ${S.busy ? 'disabled' : ''}>Remove bundle</button>` : ''}<button class="btn primary" data-build ${n < 2 || bad || S.busy ? 'disabled' : ''}>${st.exists ? 'Rebuild bundle' : 'Build bundle'}</button></span></div>
    ${S.log.length ? `<div class="blog" id="blog">${S.log.map(l => `<div class="${esc(l.level || '')}">${esc(l.line)}</div>`).join('')}</div>` : ''}
  </div></section>`;
}
function checkCard(st) {
  if (!st.exists) return '';
  const c = S.check; let body;
  if (S.checking) body = '<div class="empty">Checking...</div>';
  else if (!c) body = '<div class="empty">After a game update, check that the bundle still fits the game\'s files.</div>';
  else if (c.error) body = `<div class="empty"><span class="stat bad">${esc(c.error)}</span></div>`;
  else if (!c.stale.length) body = `<div class="empty"><span class="stat ok">All ${plural(c.packages, 'package')} in the bundle match the game's current files.</span></div>`;
  else body = `<div class="empty"><span class="stat warn">${plural(c.stale.length, 'file')} ${c.stale.length === 1 ? 'does' : 'do'} not match the game's current ${c.stale.length === 1 ? 'copy' : 'copies'}. Update the mod that holds ${c.stale.length === 1 ? 'it' : 'them'}, then rebuild.</span></div>` + c.stale.map(x => `<div class="crow"><b title="${esc(x.pkg)}">${esc(x.short)}</b><span class="v">${esc(x.verdict)}</span></div>`).join('');
  return `<section class="ucard"><h2>Check against the game <button class="btn sm" data-check ${S.checking || S.busy ? 'disabled' : ''}>Check now</button></h2>${body}</section>`;
}
function render() {
  const st = S.st; const page = $('#page'), top = page.scrollTop;
  if (!st) { $('#cards').innerHTML = ''; return; }
  if (st.error) { $('#cards').innerHTML = `<div class="banner">${esc(st.error)}</div>`; return; }
  if (!st.gameFound) { $('#cards').innerHTML = '<div class="banner">Set the Marvel Rivals folder in Settings first.</div>'; return; }
  const a = document.activeElement, keep = a && a.id === 'bname' ? a.selectionStart : null;
  $('#cards').innerHTML = modsCard(st) + installedCard(st) + overlapCard(st) + buildCard(st) + checkCard(st);
  page.scrollTop = top; const bl = $('#blog'); if (bl) bl.scrollTop = bl.scrollHeight;
  if (keep != null) { const el = $('#bname'); if (el) { el.focus(); try { el.setSelectionRange(keep, keep); } catch {} } }
}

document.addEventListener('click', async ev => {
  const t = ev.target; let el;
  if ((el = t.closest('[data-add]'))) return take(api.add([el.dataset.add]));
  if (t.closest('[data-files]')) return take(api.addFiles());
  if ((el = t.closest('[data-rm]'))) return take(api.remove(el.dataset.rm));
  if ((el = t.closest('[data-up]'))) return take(api.move(el.dataset.up, -1));
  if ((el = t.closest('[data-down]'))) return take(api.move(el.dataset.down, 1));
  if (t.closest('[data-off]')) return take(api.setOff(!(S.st && S.st.off)));
  if (t.closest('[data-check]')) {
    S.checking = true; render();
    try { const r = await api.check(); S.check = r && r.error ? { error: r.error } : r; } catch (e) { S.check = { error: String(e.message || e) }; }
    S.checking = false; return render();
  }
  if (t.closest('[data-build]')) {
    S.log = []; S.check = null; S.busy = true; render();
    try { const r = await api.build(); if (r && r.error) throw new Error(r.error);
      if (r && r.cancelled) toast('Stopped');
      else if (r && r.ok) { toast(`Bundle built: ${plural(r.files, 'file')}`); if (r.warnings && r.warnings.length) r.warnings.forEach(w => S.log.push({ line: w, level: 'warn' })); }
    } catch (e) { fail(e); S.log.push({ line: String(e.message || e).replace(/^Error invoking remote method '[^']*': (Error: )?/, ''), level: 'err' }); }
    S.busy = false; return load();
  }
  if (t.closest('[data-unbundle]')) {
    if (!await AppModal.confirm('Remove the bundle?', `<span class="mono">${AppModal.esc(S.st.file)}</span> is taken out of ~mods and the mods it replaced are switched back on.`, 'Remove', true)) return;
    S.log = []; S.check = null; S.busy = true; render();
    try { const r = await api.unbundle(); if (r && r.error) throw new Error(r.error); toast('Bundle removed'); } catch (e) { fail(e); }
    S.busy = false; return load();
  }
});
document.addEventListener('change', ev => { const el = ev.target; if (el && el.id === 'bname') take(api.setName(el.value)); });
document.addEventListener('keydown', ev => { if (ev.key === 'Enter' && ev.target && ev.target.id === 'bname') ev.target.blur(); });
window.addEventListener('focus', () => { if (!S.busy) load(); });
api.onSettings(async () => { try { applyAccent((await api.getSettings()).accent); } catch {} });
try { api.onTask(e => { if (!e) return; if (e.type === 'log' && e.line) { S.log.push({ line: e.line, level: e.level || '' }); if (S.busy) render(); } }); } catch { /* no event channel */ }

(async function init() {
  try { applyAccent((await api.getSettings()).accent); } catch {}
  await load();
})();
