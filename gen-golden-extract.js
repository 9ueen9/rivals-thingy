// Writes the fake game folders + the golden output of lib/cli.js + lib/extract.js (the original JS) run against the fake rivals-cli (crates/rms-core/src/bin/fake-cli.rs).
// Run from the repo root:  cargo build -p rms-core --bin fake-cli && node gen-golden-extract.js
const fs = require('fs'), path = require('path'), os = require('os');
const ROOT = __dirname, T = path.join(ROOT, 'crates/rms-core/tests/extract');
const FAKE = path.join(ROOT, 'target/debug/fake-cli' + (process.platform === 'win32' ? '.exe' : ''));
const APP = process.env.APP_DIR || path.join(ROOT, 'app');
const X = require(path.join(APP, 'lib/extract')), { Cli, setLimits } = require(path.join(APP, 'lib/cli')), { keyOf } = require(path.join(APP, 'lib/paths'));

// ---- fixtures: three fake games
const H = ['1011', '1012'];
const pk = h => [`Marvel/Content/Marvel/Characters/${h}/${h}001/Blueprints/${h}001_ChildBP.uasset`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Blueprints/${h}001_ShowBP.uasset`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Blueprints/${h}001_LikeBP.uasset`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Blueprints/${h}001_SoundTable.uasset`,
  `Marvel/Content/Marvel/Characters/${h}/${h}001/Blueprints/${h}301_ChildBP.uasset`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Blueprints/${h}001_Extra_ChildActor_BP.uasset`];
const anims = h => [`Marvel/Content/Marvel/Characters/${h}/${h}001/Animations/${h}1_Walk.uasset !sound !bulk`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Animations/${h}1_Idle.uasset !bulk`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Animations/${h}1_Bad.uasset !err`,
  `Marvel/Content/Marvel/Characters/${h}/${h}001/Weapons/${h}_Gun_Fire.uasset !sound`, `Marvel/Content/Marvel/Characters/${h}/${h}001/Weapons/${h}_Gun_Mesh.uasset`];
const common = h => [`Marvel/Content/Marvel/Characters/Common/Anim/${h}/Skins/${h}301/Cue_A.uasset`, `Marvel/Content/Marvel/Characters/Common/Anim/${h}/Skins/${h}301/T_Tex.uasset`, `Marvel/Content/Marvel/Characters/Common/Fx/${h}/Skins/${h}301/MergeTexture/M.uasset`, `Marvel/Content/Marvel/Characters/Common/Fx/${h}/Skins/${h}301/Cue_B.uasset`,
  `Marvel/Content/Marvel/Characters/${h}/Skins/${h}301/Elsewhere.uasset`, `Marvel/Content/Marvel/Characters/Common/Fx/${h}/Skins/Odd`];
const other = ['Marvel/Content/Marvel/UI/Panel.uasset', 'Marvel/Content/Marvel/Maps/Lobby.umap'];
const CONT = {
  'pakchunk0-Windows': [...pk('1011'), ...anims('1011'), ...other],
  'pakchunk0-Windows_1_P': ['Marvel/Content/Marvel/Characters/1011/1011001/Blueprints/1011001_ChildBP.uasset', ...common('1011')],
  'pakchunk2-Windows': [...pk('1012'), ...anims('1012'), ...common('1012')],
  'pakchunk10-Windows': ['Marvel/Content/Marvel/Characters/1012/1012001/Animations/10121_Extra.uasset !sound', 'Marvel/Content/Marvel/Characters/1011/1011001/Animations/10111_Late.uasset !sound'],
  'pakchunkUI-Windows': ['Marvel/Content/Marvel/UI/1011001_ChildBP.uasset'], 'pakchunkMap12-Windows': ['Marvel/Content/Marvel/Maps/1011001_ShowBP.uasset'], 'pakchunkLocres-Windows': ['x/1011001_LikeBP.uasset'],
  'global': ['x/global.uasset']
};
function writeGame(name, mut) {
  const d = path.join(T, name, 'MarvelGame/Marvel/Content/Paks'); fs.rmSync(path.join(T, name), { recursive: true, force: true }); fs.mkdirSync(path.join(d, '~mods'), { recursive: true });
  for (const [k, v] of Object.entries(CONT)) fs.writeFileSync(path.join(d, k + '.utoc'), mut(k, v).join('\n') + '\n');
  fs.writeFileSync(path.join(d, '~mods', 'mod.utoc'), 'x\n'); fs.writeFileSync(path.join(d, 'pakchunk0-Windows.ucas'), 'not a container');
}
writeGame('ok', (k, v) => v); writeGame('failone', (k, v) => k === 'pakchunk2-Windows' ? ['FAIL'] : v); writeGame('allfail', () => ['FAIL']);
fs.rmSync(path.join(T, 'empty'), { recursive: true, force: true }); fs.mkdirSync(path.join(T, 'empty/MarvelGame/Marvel/Content/Paks'), { recursive: true }); fs.writeFileSync(path.join(T, 'empty/MarvelGame/Marvel/Content/Paks/global.utoc'), 'x\n');

// ---- helpers shared by the scenario and the Rust test
const fnv = b => { let h = 0xcbf29ce484222325n; for (const x of b) { h ^= BigInt(x); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16).padStart(16, '0'); };
function tree(root) {
  const out = []; (function w(d) { for (const e of fs.readdirSync(d, { withFileTypes: true }).sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0)) { const f = path.join(d, e.name); if (e.isDirectory()) { out.push('D ' + path.relative(root, f).split(path.sep).join('/')); w(f); } else { let b = fs.readFileSync(f); let extra = ''; const n = b.length; if (e.name === '.mrswapper-stamp.json') { extra = b.toString().replace(/"at":"[^"]*"/, '"at":"X"'); b = Buffer.from(extra); extra = ' ' + extra; } out.push(`F ${path.relative(root, f).split(path.sep).join('/')} ${e.name === '.mrswapper-stamp.json' ? n : b.length} ${fnv(b)}${extra}`); } } })(root); return out;
}
const copyDir = (a, b) => { fs.mkdirSync(b, { recursive: true }); for (const e of fs.readdirSync(a, { withFileTypes: true })) { const s = path.join(a, e.name), d = path.join(b, e.name); e.isDirectory() ? copyDir(s, d) : fs.copyFileSync(s, d); } };

async function scenario() {
  const lines = []; const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'rms-x-')); let game = '', cacheRoot = '', n = 0;
  setLimits({ limit: 4 });
  const norm = (s) => s.split(tmp).join('$TMP').replace(/ in \d+\.\ds/g, ' in Xs').replace(/\\/g, '/');
  const mkcli = () => new Cli({ exe: FAKE, gameRoot: game });
  const run = async (fn, label) => {
    const ev = []; const emit = e => { if (e.type === 'log') ev.push(`L ${e.level || ''}|${norm(e.line)}`); };
    let res; try { res = await fn(emit); } catch (e) { res = 'err ' + norm(String(e.message)); }
    lines.push(label); lines.push('= ' + (typeof res === 'string' ? res : JSON.stringify(res))); lines.push(...ev); return res;
  };
  const ctx = (emit, jobs, force) => ({ cli: mkcli(), gameRoot: game, cache: new X.GameCache(path.join(cacheRoot, 'game-extract')), emit, cancelled: () => false, force: !!force, jobs });
  for (const raw of fs.readFileSync(path.join(T, 'scenario.txt'), 'utf8').split('\n').filter(Boolean)) {
    const [op, a, b] = raw.split(' ');
    if (op === 'game') { game = path.join(tmp, 'g' + (++n)); copyDir(path.join(T, a), game); lines.push('## ' + raw); }
    else if (op === 'cache') { cacheRoot = path.join(tmp, 'c' + (++n)); fs.mkdirSync(cacheRoot, { recursive: true }); lines.push('## ' + raw); }
    else if (op === 'list') { for (const all of [false, true]) { const c = X.listContainers(game, all); lines.push(`## list all=${all}: ` + c.map(x => `${x.name}:${x.size}`).join(',') + ' sig=' + X.signature(c)); } }
    else if (op === 'addcontainer') { fs.writeFileSync(path.join(game, 'MarvelGame/Marvel/Content/Paks', a), 'Marvel/Content/Marvel/Characters/1011/1011001/Blueprints/1011999_ChildBP.uasset\n'); lines.push('## ' + raw); }
    else if (op === 'unprune') { const c = new X.GameCache(path.join(cacheRoot, 'game-extract')); const st = c.readStamp(); if (st) { delete st.pruned; c.writeStamp(st); } lines.push('## ' + raw);
      // an old-style cache holds an animation without sounds: the clean-up has something to remove
      const d = path.join(cacheRoot, 'game-extract/Marvel/Content/Marvel/Characters/1011/1011001/Animations'); fs.mkdirSync(d, { recursive: true }); fs.writeFileSync(path.join(d, 'Old.uasset'), 'no sounds here'); fs.writeFileSync(path.join(d, 'Old.uexp'), 'x'); fs.writeFileSync(path.join(d, 'Old.ubulk'), Buffer.alloc(600000)); }
    else if (op === 'fresh') { const c = new X.GameCache(path.join(cacheRoot, 'game-extract')); lines.push(`## fresh=${X.isFresh(game, c)}`); continue; }
    else if (op === 'base') { const jobs = +a, force = b === 'force'; await run(async emit => { const r = await X.ensureBase(ctx(emit, jobs, force)); return { fresh: r.fresh, n: r.containers.length }; }, '## ' + raw); lines.push(...tree(cacheRoot)); }
    else if (op === 'hero') { const jobs = +b; await run(async emit => { const r = await X.ensureHero(ctx(emit, jobs), a); return { fresh: r.fresh }; }, '## ' + raw); lines.push(...tree(cacheRoot)); }
  }
  fs.rmSync(tmp, { recursive: true, force: true }); return lines;
}

// ---- pure functions
function pure() {
  const o = [];
  for (const l of fs.readFileSync(path.join(T, 'pure.txt'), 'utf8').split('\n').filter(Boolean)) {
    const [op, a, b] = l.split(' ');
    if (op === 'natural') o.push(`${l} => ${Math.sign(X.naturalCompare(a, b))}`);
    if (op === 'skip') o.push(`${l} => ${/^pakchunk(Common|Env|HQ|Locres|Map\d*|Movies|ShaderAsset|UI|VFX|Wwise)(-|_|$)/i.test(a)}`);
    if (op === 'key') o.push(`${l} => ${keyOf(a)}`);
  }
  const list = ['Marvel/Content/Marvel/Characters/1011/1011001/Blueprints/1011001_ChildBP.uasset', 'Marvel\\Content\\Characters\\1011\\1011001\\1011001_ChildBP.UASSET', 'a/1011001_ChildBP.uexp', 'a/1011001_childactor_bp.uasset', 'a/101100_ChildBP.uasset', 'a/10110011_ChildBP.uasset', 'a/1012001_ChildBP.uasset', 'a/1011001_ChildBP.uasset', 5, null, 'a/x_1011001_ChildBP.uasset', 'a/1011001_ChildActor_BP.uasset', 'a/1011001_ChildBPx.uasset'];
  o.push('expected=' + X.expectedSkins(list));
  return o;
}

// ---- cli.js
async function cliCases() {
  setLimits({ limit: 2 }); const o = []; const cli = new Cli({ exe: FAKE, gameRoot: 'GR', usmap: 'U.usmap' });
  const show = r => o.push(JSON.stringify({ code: r.code, out: r.out.replace(/\r/g, ''), err: r.err.replace(/\r/g, ''), docs: r.docs, error: r.error }));
  o.push('# echo json'); show(await cli.run(['echo', 'a', 'b c', 'd"e'], { json: true }));
  o.push('# echo plain'); show(await cli.run(['echo', 'x']));
  o.push('# docs'); show(await cli.run(['docs'], { json: true }));
  o.push('# exit 3 with text'); show(await cli.run(['exit', '3', 'bad', 'thing']));
  o.push('# exit 4 json'); show(await cli.run(['exit', '4', 'oops'], { json: true }));
  o.push('# unknown'); show(await cli.run(['nope']));
  o.push('# no usmap'); show(await new Cli({ exe: FAKE }).run(['echo', 'z']));
  const fb = new Cli({ exe: FAKE, usmap: 'orig.usmap' }); fb.usmapFallback = f => f.replace(/\.usmap$/, '.fixed.usmap');
  o.push('# usmap fallback'); show(await fb.run(['usmap'], { json: true })); o.push('usmap now ' + fb.usmap);
  show(await fb.run(['usmap'], { json: true }));
  const bad = new Cli({ exe: path.join(T, 'does-not-exist') }); const r = await bad.run(['echo']); o.push(`# spawn failure code=${r.code} hasError=${!!r.error} docs=${r.docs.length}`);
  const c2 = new Cli({ exe: FAKE }); const p = c2.run(['sleep', '3000']); setTimeout(() => c2.cancel(), 300); const t0 = Date.now(); const rr = await p; o.push(`# cancel running: code!=0 ${rr.code !== 0} fast=${Date.now() - t0 < 2500}`);
  const rr2 = await c2.run(['echo', 'after']); o.push(`# after cancel: still cancelled? code=${rr2.code} error=${rr2.error}`);
  const docs = require(path.join(APP, 'lib/json')).parseJsonDocs; const pj = [];
  for (const t of ['', 'no json', '{"a":1}{"b":[1,2,{"c":"}"}]}', 'x {"a":"\\"}"} y [1,2] z', '{broken', '{"a":1', '[1,2', '{"a":1}}{"b":2}', '"str" {"k":"v"}', '{"a":\n"\\\\"}\n{"b":2}'])
    pj.push(JSON.stringify(t) + ' => ' + JSON.stringify(docs(t)));
  o.push('# parse'); o.push(...pj);
  return o;
}
(async () => {
  fs.writeFileSync(path.join(T, 'golden.txt'), (await scenario()).join('\n') + '\n');
  fs.writeFileSync(path.join(T, 'pure-golden.txt'), pure().join('\n') + '\n');
  fs.writeFileSync(path.join(T, 'cli-golden.txt'), (await cliCases()).join('\n') + '\n');
  console.log('golden written');
})();
