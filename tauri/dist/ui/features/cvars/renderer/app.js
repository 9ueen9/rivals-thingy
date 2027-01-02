'use strict';
const $ = id => document.getElementById(id), say = t => $('msg').textContent = String(t && t.message || t);
const esc = s => String(s).replace(/[&<>"]/g, c => '&#' + c.charCodeAt(0) + ';');
const PRESETS = [['r.ScreenPercentage','Render scale',30,100,1,100],['r.AntiAliasingMethod','AA (1 = FXAA)',0,4,1,1],['r.Tonemapper.Sharpen','Sharpen',0,3,0.1,0],['t.MaxFPS','Max FPS',0,500,5,240],['r.ViewDistanceScale','View distance',0.4,2,0.1,1],['r.MotionBlurQuality','Motion blur',0,4,1,0],['r.BloomQuality','Bloom',0,5,1,5],['r.ShadowQuality','Shadows',0,5,1,3],['r.DepthOfFieldQuality','Depth of field',0,2,1,0],['r.MaxAnisotropy','Texture filtering',1,16,1,8],['','Custom',0,1,1,0]];
let list = [];
const field = (r, i, k, name, type = 'number') => `<label>${name} <input type="${type}" step="any" data-i="${i}" data-k="${k}" value="${esc(r[k])}"></label>`;
function render() {
  $('list').innerHTML = list.map((r, i) => `<section class="cv"><div>${field(r, i, 1, 'Label', 'text')}${field(r, i, 0, 'CVar', 'text')}<button class="btn sm" data-del="${i}">Remove</button></div>
  <div><input type="range" data-i="${i}" data-k="5" min="${esc(r[2])}" max="${esc(r[3])}" step="${esc(r[4])}" value="${esc(r[5])}" aria-label="Default">${field(r, i, 5, 'Default')}</div>
  <div>${field(r, i, 2, 'Min')}${field(r, i, 3, 'Max')}${field(r, i, 4, 'Step')}</div></section>`).join('');
}
$('list').addEventListener('input', e => {
  const { i, k } = e.target.dataset; if (i === undefined) return;
  list[i][k] = e.target.value;
  if (k === '5') for (const el of $('list').querySelectorAll(`[data-i="${i}"][data-k="5"]`)) if (el !== e.target) el.value = e.target.value;
});
$('list').addEventListener('change', e => { if (e.target.type !== 'range') render(); });
$('list').addEventListener('click', e => { const d = e.target.dataset.del; if (d !== undefined) { list.splice(d, 1); render(); } });
$('pick').innerHTML = PRESETS.map((p, i) => `<option value="${i}">${p[1]}</option>`).join('');
$('plus').onclick = () => { list.push(PRESETS[$('pick').value].map(String)); render(); };
const send = async build => {
  $('save').disabled = $('build').disabled = true; say(build ? 'Building...' : 'Saving...');
  try { say(await api.save(list, build)); } catch (e) { say(e); }
  $('save').disabled = $('build').disabled = false;
};
$('save').onclick = () => send(false); $('build').onclick = () => send(true);
async function accent() {
  try {
    const hex = (await api.getSettings()).accent; if (!/^#[0-9a-f]{6}$/i.test(hex || '')) return;
    const c = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)), s = document.documentElement.style;
    const l = c.map(v => (v /= 255) <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4);
    s.setProperty('--accent', hex); s.setProperty('--accent-rgb', c.join()); s.setProperty('--accent-ink', .2126 * l[0] + .7152 * l[1] + .0722 * l[2] > .3 ? '#11150a' : '#ffffff');
  } catch {}
}
api.onSettings(accent); accent();
api.state().then(s => { list = s.cvars; render(); }, say);
