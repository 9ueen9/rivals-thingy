'use strict';
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const PAGE = 150;
const S = { res: null, at: 0, tab: 'real', filter: '', open: new Set(), shown: { real: PAGE, merged: PAGE, mods: 60 }, busy: false, token: 0, error: '', cfg: {}, cancelled: false };
const baseOf = n => String(n).replace(/\\/g, '/').split('/').pop().replace(/\.(pak|utoc|ucas)$/i, '');
function toast(msg, ms = 2600) { const t = $('#toast'); t.textContent = msg; t.hidden = false; clearTimeout(toast.t); toast.t = setTimeout(() => t.hidden = true, ms); }
function applyAccent(hex) {
  if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)); const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const L = .2126 * lin(r) + .7152 * lin(g) + .0722 * lin(b), root = document.documentElement.style;
  root.setProperty('--accent', hex); root.setProperty('--accent-rgb', `${r},${g},${b}`); root.setProperty('--accent-ink', L > .3 ? '#11150a' : '#ffffff');
}

const match = (c, q) => !q || c.asset.toLowerCase().includes(q) || c.mods.some(m => m.toLowerCase().includes(q));
function fileItem(c, kind) {
  const holders = c.mods.map((m, i) => `<div><span>${esc(baseOf(m))}</span>${i === 0 ? '<span class="tag act">Active</span>' : '<span class="tag ovr">Overridden</span>'}${kind === 'merged' && i === 0 ? '' : ''}</div>`).join('');
  return `<div class="item"><div class="file" title="${esc(c.asset)}"><span class="p">${esc(c.asset)}</span>${kind === 'merged' ? '<span class="tag mrg">Merged</span>' : ''}${c.overridesGame ? '<span class="tag van" title="The base game ships this file; each mod here replaces it.">Vanilla override</span>' : ''}</div><div class="holders">${holders}</div></div>`;
}
function more(key, left) { return left > 0 ? `<div class="more"><button class="btn" data-more="${key}">Show ${Math.min(PAGE, left)} more (${left} left)</button></div>` : ''; }

function renderList() {
  const el = $('#list'), r = S.res, q = S.filter.trim().toLowerCase();
  let head = '';
  if (S.error) { head = `<div class="note err"><b>The check failed.</b> ${esc(S.error)}</div>`; if (!r) { el.innerHTML = head + '<div class="empty">Press <b>Scan</b> to try again.</div>'; return; } }
  else if (!r) { el.innerHTML = '<div class="empty"><b>Not checked yet.</b><br>Press <b>Scan</b> to check the mods in <span class="mono">~mods</span> for files that more than one of them carries.<br>It reads each mod\'s file index only, so it takes a few seconds. Nothing runs by itself.</div>'; return; }
  let html = head;
  if (S.tab === 'real') {
    const list = r.real.filter(c => match(c, q));
    if (r.scanned < 2) html += `<div class="empty"><b>${esc(r.summary)}</b></div>`;
    else if (!r.real.length) html += `<div class="empty"><b>No conflicts.</b><br>${esc(r.summary)}${r.merged.length ? '<br>The files shared by Skin Swap and No Shake are under <b>Merged</b>.' : ''}</div>`;
    else {
      html += `<div class="note">Where two mods carry the same file, the game uses the copy of the <b>first</b> one: the highest <span class="mono">_&lt;number&gt;_P</span>, then the name that sorts first alphabetically.${list.length !== r.real.length ? ` Showing ${list.length} of ${r.real.length}.` : ''}</div>`;
      html += list.slice(0, S.shown.real).map(c => fileItem(c, 'real')).join('') + more('real', list.length - S.shown.real);
      if (!list.length) html += '<div class="empty">No file matches the filter.</div>';
    }
  } else if (S.tab === 'merged') {
    const list = r.merged.filter(c => match(c, q));
    html += `<div class="note merge"><b>Merged by design.</b> These files are carried by the No Shake mod and by Skin Swap mods. No Shake's animation montages carry Skin Swap's sound changes, and Skin Swap leaves the shared files out of its own output, so nothing is lost; they are listed here for information only.</div>`;
    if (!r.merged.length) html += '<div class="empty">No file is shared by No Shake and a Skin Swap mod.</div>';
    else { html += list.slice(0, S.shown.merged).map(c => fileItem(c, 'merged')).join('') + more('merged', list.length - S.shown.merged); if (!list.length) html += '<div class="empty">No file matches the filter.</div>'; }
  } else {
    const mods = r.mods.filter(m => !q || m.name.toLowerCase().includes(q));
    if (!r.mods.length) html += '<div class="empty">No mod shares a file with another one.</div>';
    html += mods.slice(0, S.shown.mods).map(m => {
      const open = S.open.has(m.name); let files = '';
      if (open) { const own = r.real.filter(c => c.mods.some(x => baseOf(x) === m.name)); files = `<div class="with">${m.with.length ? 'Shares files with: ' + esc(m.with.join(', ')) : 'Only merged files (Skin Swap + No Shake).'}</div><div class="files">${own.slice(0, 300).map(c => `<div title="${esc(c.asset)}">${c.mods[0] && baseOf(c.mods[0]) === m.name ? 'wins&nbsp;&nbsp;' : 'loses '}&nbsp;${esc(c.asset)}</div>`).join('')}${own.length > 300 ? `<div>... and ${own.length - 300} more (use Copy report)</div>` : ''}</div>`; }
      return `<div class="mod ${open ? 'open' : ''}" data-mod="${esc(m.name)}"><div class="hd"><span class="chev">&#9654;</span><span class="nm">${esc(m.name)}</span><span class="cnt">${m.files ? `${m.files} file${m.files === 1 ? '' : 's'} (wins ${m.wins}, overridden ${m.overridden})` : ''}${m.files && m.merged ? ' · ' : ''}${m.merged ? `${m.merged} merged` : ''}</span></div><div class="bd">${files}</div></div>`;
    }).join('') + more('mods', mods.length - S.shown.mods);
  }
  el.innerHTML = html;
}
function render() {
  const r = S.res;
  $('#n-real').textContent = r ? r.real.length : 0; $('#n-merged').textContent = r ? r.merged.length : 0; $('#n-mods').textContent = r ? r.mods.length : 0;
  $('#sub').textContent = r ? r.summary + (S.at ? ' Checked ' + new Date(S.at).toLocaleTimeString() + '.' : '') : '';
  $('#btn-copy').hidden = !r; document.querySelectorAll('#tabs button').forEach(b => b.classList.toggle('on', b.dataset.tab === S.tab));
  const b = $('#btn-refresh'); b.classList.toggle('spin', S.busy); $('span', b).textContent = S.busy ? 'Checking...' : 'Scan';
  renderList();
}

function setResult(p) { if (p && p.result) { S.res = p.result; S.at = p.at || Date.now(); S.error = ''; S.shown = { real: PAGE, merged: PAGE, mods: 60 }; } }
async function check() {
  const my = ++S.token; S.busy = true; S.error = ''; render();
  let r; try { r = await api.check(); } catch (e) { r = { error: e.message }; }
  if (my !== S.token) return;                                  // a newer Refresh took over
  S.busy = false;
  if (r && r.cancelled) { render(); return; }
  if (r && r.error) { S.error = r.error; toast(r.busy ? 'Another task is running' : 'The check failed'); render(); return; }
  setResult(r); render();
}
async function refresh() {
  if (S.busy) {                                                // stop the running check, then check again
    const r = await api.refresh();
    if (r && r.state === 'other') return toast((r.by || 'Another tool') + ' is busy');
    if (r && r.state === 'build') return toast('A task is running');
  }
  check();
}
$('#btn-refresh').onclick = refresh;
$('#btn-mods').onclick = () => api.openMods();
$('#btn-copy').onclick = () => {
  const r = S.res; if (!r) return; const L = [r.summary, ''];
  for (const c of r.real) { L.push(c.asset + (c.overridesGame ? '  (the game\'s own file)' : '')); c.mods.forEach((m, i) => L.push('    ' + baseOf(m) + (i === 0 ? '  loads' : ''))); }
  if (r.merged.length) { L.push('', `Merged (${r.merged.length}, Skin Swap + No Shake):`); for (const c of r.merged) L.push('  ' + c.asset + '  <-  ' + c.mods.map(baseOf).join(', ')); }
  L.push('', 'Load order: the highest _<number>_P loads first; with the same number the name that sorts first alphabetically.');
  copyText(L.join('\n'), $('#btn-copy')).then(ok => toast(ok ? 'Report copied' : 'Could not copy the report'));
};
$('#tabs').addEventListener('click', e => { const b = e.target.closest('button'); if (b) { S.tab = b.dataset.tab; render(); } });
$('#filter').addEventListener('input', e => { S.filter = e.target.value; S.shown = { real: PAGE, merged: PAGE, mods: 60 }; renderList(); });
$('#list').addEventListener('click', e => {
  const mo = e.target.closest('[data-more]'); if (mo) { S.shown[mo.dataset.more] += mo.dataset.more === 'mods' ? 60 : PAGE; return renderList(); }
  const m = e.target.closest('.hd'); if (m) { const n = m.parentElement.dataset.mod; S.open.has(n) ? S.open.delete(n) : S.open.add(n); renderList(); }
});
api.onTask(m => { if (m.type === 'report') { setResult(m); S.busy = false; render(); toast('Conflict check updated'); } });
api.onSettings(async () => { try { const cfg = await api.getSettings(); S.cfg = cfg; applyAccent(cfg.accent); if (S.res) { const l = await api.last(); if (l && l.result) { setResult({ ...l, at: S.at }); render(); } } } catch {} });

(async function init() {
  try { S.cfg = await api.getSettings(); applyAccent(S.cfg.accent); const l = await api.last(); if (l && l.result) setResult(l); } catch {}
  render();           // nothing is checked until Refresh is pressed
})();
