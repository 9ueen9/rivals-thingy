const fs=require('fs'),path=require('path'),os=require('os');
const I=require(path.join(__dirname,'../../app/lib/install.js'));
const d=fs.mkdtempSync(path.join(os.tmpdir(),'rc-')); const src=path.join(d,'src');
const mk=(rel)=>{const f=path.join(src,rel);fs.mkdirSync(path.dirname(f),{recursive:true});fs.writeFileSync(f+'.uasset','a');fs.writeFileSync(f+'.uexp','b');};
const A='Marvel/Content/Marvel/Characters/1061/1061001/Animations/';
mk(A+'x1');mk(A+'bad');mk(A+'x2');mk('Marvel/Content/Marvel/Characters/1061/1061001/1061001_ShowBP');
const cli={run:async a=>{ if(a[1]==='pack'){const bad=fs.existsSync(path.join(src,A,'bad.uasset'));return bad?{error:'thread panicked: index out of bounds',out:''}:{out:'ok',code:0};} return {out:'',code:0,docs:[]}; }};
const logs=[];
(async()=>{const r=await I._recover?.({cli,srcDir:src,cancelled:()=>false},['mods','pack'],l=>logs.push(l)); const assert=require('assert');assert.deepStrictEqual(r.skipped,['bad']);console.log('recover ok', fs.existsSync(path.join(src,A,'x1.uasset')), fs.existsSync(path.join(src,'Marvel/Content/Marvel/Characters/1061/1061001/1061001_ShowBP.uasset')));})();
(async () => {
  const I = require(path.join(__dirname, '../../app/lib/install.js')), fs = require('fs'), os = require('os'), assert = require('assert');
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'cr-')), src = path.join(d, 'src');
  for (const n of ['a/ok1', 'a/boom', 'b/ok2']) { const f = path.join(src, n); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f + '.uasset', n); fs.writeFileSync(f + '.uexp', 'x'); }
  const cli = { run: async a => (a[1] === 'pack' && fs.existsSync(path.join(a[2], 'a/boom.uasset'))) ? { error: 'panicked: index out of bounds' } : { out: '', code: 0 } };
  const logs = []; await I._crashers({ cli, srcDir: src, cancelled: () => false }, ['mods', 'pack', src, '--to', 'S'], l => logs.push(l));
  assert.ok(logs.some(l => l.includes('a/boom')) && !logs.some(l => l.includes('ok1') && l.startsWith('  ')), logs.join('|')); console.log('crashers ok');
})();
