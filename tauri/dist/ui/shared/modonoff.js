'use strict';
/* A switch in the page header that turns the page's installed mod on or off in the game (its files get / lose .disabled). Nothing inside the mod changes. */
(() => {
  const api = window.api; if (!api || !api.editMods || !api.modsEnable) return;
  const host = document.getElementById('out-name'); if (!host) return;
  const el = document.createElement('div'); el.className = 'opt'; el.id = 'main-onoff'; el.hidden = true;
  el.title = 'Switch this mod on or off in the game - the same as adding .disabled to its files. Nothing in the mod changes.';
  el.innerHTML = '<button type="button" class="tog" id="main-onoff-b" aria-label="Mod switched on"></button><span id="main-onoff-l"></span>';
  host.insertAdjacentElement('afterend', el);   // right under the mod name, like the switches of the other cards
  const b = el.querySelector('button'), l = el.querySelector('span'); let mod = null, busy = false;
  const paint = () => { el.hidden = !mod; if (!mod) return; b.classList.toggle('on', mod.enabled !== false); b.disabled = busy; l.textContent = mod.enabled === false ? 'Switched off' : 'Switched on'; };
  async function refresh() {
    try { const r = await api.editMods(); const names = (r.mods || []); mod = names.find(m => m.name === r.built) || names.find(m => m.name === r.current) || null; } catch { mod = null; }
    paint();
  }
  b.addEventListener('click', async () => {
    if (!mod || busy) return; busy = true; const on = mod.enabled === false; paint();
    try { const r = await api.modsEnable({ name: mod.name, on }); if (r && r.ok) { mod.enabled = on; if (window.toast) window.toast(`${mod.name} switched ${on ? 'on' : 'off'}${on ? '' : ' - the game will not load it'}`); } else if (window.toast) window.toast((r && r.error) || 'Could not switch it'); }
    catch (e) { if (window.toast) window.toast(e.message); }
    busy = false; paint();
  });
  window.addEventListener('focus', refresh); const tabs = document.getElementById('tabs'); if (tabs) tabs.addEventListener('click', () => setTimeout(refresh, 300));
  try { api.onTask && api.onTask(e => { if (e && e.type === 'done') setTimeout(refresh, 800); }); } catch { /* no event channel */ }
  setTimeout(refresh, 600);
})();
