"""Table-edit golden files: builds the small table fixtures of test/*_table_test.py under tests/tables/, runs the Python builders
(engine/mrswap.py) over many record sets and writes what they did to tests/tables/golden.txt. `cargo test --test tables_golden` must match."""
import sys, os, io, shutil, struct, importlib.util, contextlib, tempfile, itertools
ROOT = os.path.dirname(os.path.abspath(__file__)); T = os.path.join(ROOT, 'test'); sys.path.insert(0, T)
import synth
spec = importlib.util.spec_from_file_location('mr', os.path.join(ROOT, 'engine', 'mrswap.py')); mr = importlib.util.module_from_spec(spec); spec.loader.exec_module(mr)
OUT = os.path.join(ROOT, 'crates/rms-core/tests/tables')
if os.path.exists(OUT): shutil.rmtree(OUT)
os.makedirs(OUT)

def fnv(b):
    h = 0xcbf29ce484222325
    for x in b: h = ((h ^ x) * 0x100000001b3) & 0xffffffffffffffff
    return '%016x' % h

SCRATCH = tempfile.mkdtemp(); _real = tempfile.mkdtemp; counter = [0]
def run_fixture(script, cut=None):
    """run a test script's fixture-building part with tempfile.mkdtemp inside SCRATCH; return its work dir"""
    src = open(os.path.join(T, script)).read()
    if cut: src = src[:src.index(cut)]
    counter[0] += 1; work = os.path.join(SCRATCH, 'w%d' % counter[0]); os.makedirs(work)
    first = [True]
    def mk(*a, **k):
        if first[0]: first[0] = False; return work
        d = _real(dir=SCRATCH); return d
    tempfile.mkdtemp = mk
    try: exec(compile(src, script, 'exec'), {'__file__': os.path.join(T, script), '__name__': 'fixture'})
    finally: tempfile.mkdtemp = _real
    return work

def keep(work, sub, name):
    d = os.path.join(OUT, name); shutil.copytree(os.path.join(work, sub), d); return d

w = run_fixture('mvp_table_test.py', '# a table that does not match its dump is refused'); keep(w, 'mvp', 'mvp')
bad = os.path.join(OUT, 'mvp-bad'); shutil.copytree(os.path.join(OUT, 'mvp'), bad); u = open(os.path.join(bad, 'UIHeroMVPTable.uexp'), 'rb').read(); open(os.path.join(bad, 'UIHeroMVPTable.uexp'), 'wb').write(u[:-10])
nojson = os.path.join(OUT, 'mvp-nojson'); shutil.copytree(os.path.join(OUT, 'mvp'), nojson); os.remove(os.path.join(nojson, 'UIHeroMVPTable.json'))
os.makedirs(os.path.join(OUT, 'empty'))
bk = os.path.join(OUT, 'mvp-bulk'); shutil.copytree(os.path.join(OUT, 'mvp'), bk)
_b, _h = mr.parse(os.path.join(bk, 'UIHeroMVPTable.uasset')); _b = bytearray(_b); struct.pack_into('<q', _b, _h['tail'] + 76, 12345); open(os.path.join(bk, 'UIHeroMVPTable.uasset'), 'wb').write(bytes(_b))
w = run_fixture('skin_table_test.py'); keep(w, 't', 'skin')
bad = os.path.join(OUT, 'skin-bad'); shutil.copytree(os.path.join(OUT, 'skin'), bad); u = open(os.path.join(bad, 'UISkinTable.uexp'), 'rb').read(); open(os.path.join(bad, 'UISkinTable.uexp'), 'wb').write(u[:-3])
nj = os.path.join(OUT, 'skin-nojson'); shutil.copytree(os.path.join(OUT, 'skin'), nj); os.remove(os.path.join(nj, 'UISkinTable.json'))
w = run_fixture('voice_table_test.py'); keep(w, 't', 'voice'); keep(w, 't2', 'voice2'); keep(w, 't3', 'voice3')
w = run_fixture('anim_files_test.py'); keep(w, 't', 'files'); keep(w, 'van', 'vfiles')
w = run_fixture('hero_table_test.py'); keep(w, 't', 'hero'); keep(w, 'ti', 'item'); keep(w, 'ti2', 'item2')
bad = os.path.join(OUT, 'voice-bad'); shutil.copytree(os.path.join(OUT, 'voice'), bad); u = open(os.path.join(bad, 'MarvelHeroSkinTable.uexp'), 'rb').read(); open(os.path.join(bad, 'MarvelHeroSkinTable.uexp'), 'wb').write(u[:-5])
# an item table where the default portrait's name pair is in the data twice
d3 = os.path.join(OUT, 'item3'); shutil.copytree(os.path.join(OUT, 'item'), d3); u = open(os.path.join(d3, 'MarvelItemTable.uexp'), 'rb').read(); open(os.path.join(d3, 'MarvelItemTable.uexp'), 'wb').write(u[:-4] + u[12:28] + b'TAIL')
# a hero-table fixture where the select-hero portrait is missing, and one hero with the portrait twice in the item table
# chains of recolors
V9 = os.path.join(OUT, 'v9'); os.makedirs(V9)
for skin, parent in (('502', '001'), ('504', '001'), ('505', '504'), ('506', '505'), ('507', '506'), ('508', '507'), ('300', '300'), ('509', '999')):
    for k in ('Child',):
        ua, ux = synth.bp_pair('1014', skin, k, parent_skin=parent)
        d = os.path.join(V9, 'Marvel', 'Content', 'Marvel', 'Characters', '1014', '1014' + skin); os.makedirs(d, exist_ok=True)
        open(os.path.join(d, '1014%s_%sBP.uasset' % (skin, k)), 'wb').write(ua); open(os.path.join(d, '1014%s_%sBP.uexp' % (skin, k)), 'wb').write(ux)

def rec(s):
    f = s.split(',')
    dash = lambda x: None if x == '-' else ([] if x == '~' else x.split('+'))
    d = dict(char=f[0], skin=f[1], target=f[2])
    if f[3] != '-': d['sources'] = dash(f[3])
    if f[4] != '-': d['voice'] = f[4]
    if f[5] == '1': d['look'] = True
    if f[6] != '-': d['have'] = dash(f[6])
    if len(f) > 7:
        if 'nostate' in f[7]: d['lookState'] = False
        if 'nores' in f[7]: d['lookRes'] = False
        if 'files' in f[7]: d['lookFiles'] = True
    return d
SC = [
 ('mvp', 'mvp', ['1011,304,001,-,-,0,-', '1011,304,001,-,-,0,-;1012,400,001,-,-,0,-', '1011,399,001,-,-,0,-', '1011,399,001,399+305,-,0,-', '1011,305,001,-,-,0,-', '1011,304,999,-,-,0,-', '1011,304,001,399+304,-,0,-',
                   '1011,304,001,-,-,0,-;1011,305,001,-,-,0,-', '1012,400,001,-,-,0,-;1011,304,001,-,-,0,-;1011,399,001,399+305,-,0,-', '1013,304,001,-,-,0,-', '1011,304,001,~,-,0,-', '1011,001,001,-,-,0,-']),
 ('mvp', 'mvp-bad', ['1011,304,001,-,-,0,-']), ('mvp', 'mvp-bulk', ['1011,304,001,-,-,0,-']), ('mvp', 'mvp-nojson', ['1011,304,001,-,-,0,-']), ('mvp', 'empty', ['1011,304,001,-,-,0,-']),
 ('skin', 'skin', ['1011,506,001,-,-,0,-', '1011,505,001,505+304,-,0,-', '1011,505,001,-,-,0,-', '1011,506,001,-,-,0,-;1011,304,001,-,-,0,-', '1011,999,001,-,-,0,-', '1011,506,777,-,-,0,-', '1011,304,001,-,-,0,-', '1011,506,506,-,-,0,-', '1011,506,001,~,-,0,-']),
 ('skin', 'skin-bad', ['1011,506,001,-,-,0,-']), ('skin', 'skin-nojson', ['1011,506,001,-,-,0,-']), ('skin', 'empty', ['1011,506,001,-,-,0,-']),
 ('voice', 'voice', ['1016,502,001,-,502,0,-', '1016,504,502,-,504,0,-', '1016,999,001,-,999,0,-', '1016,502,001,-,502,1,-', '1016,502,001,-,-,1,-', '1016,502,001,-,-,0,-', '1016,504,001,504+502,504,0,-', '1016,502,502,-,502,0,-', '1016,502,001,-,504,0,-', '1017,502,001,-,502,0,-', '1016,502,001,502,502,1,-', '1016,505,001,505+502,502,1,-']),
 ('voice', 'voice2', ['1020,302,001,-,-,1,-', '1020,302,001,-,-,0,-', '1020,302,001,-,302,1,-', '1020,302,001,-,-,1,-;1020,302,001,-,-,1,-', '1020,999,001,-,-,1,-', '1020,302,001,302,-,1,-']),
 ('voice', 'voice3', ['1016,004,001,004+002,-,1,-', '1016,004,001,004+002,-,1,-,nores', '1016,004,001,004+002,-,1,-,nostate', '1016,004,001,004+002,-,1,-,nostate+nores', '1016,002,001,-,-,1,-', '1016,004,001,-,-,1,-', '1016,502,001,-,-,1,-']),
 ('files', 'files', ['1016,004,001,004+002,-,1,-,files', '1016,004,001,004+002,-,1,-', '1016,002,001,-,-,1,-,files', '1016,502,001,-,-,1,-,files', '1016,502,001,-,-,0,-,files', '1016,001,001,-,-,1,-,files', '1016,502,502,-,-,1,-,files',
                     '1016,999,001,-,-,1,-,files', '1016,004,001,004+002,-,1,-,files;1016,502,001,-,-,1,-,files', '1016,004,001,004+002,-,1,-,nostate+files', '1016,004,001,~,-,1,-,files', '1016,506,001,506+504,-,1,-,files', '1016,506,001,-,-,1,-,files']),
 ('files', 'empty', ['1016,004,001,004+002,-,1,-,files']),
 ('voice', 'empty', ['1020,302,001,-,-,1,-']), ('voice', 'voice-bad', ['1016,502,001,-,502,0,-']),
 ('hero', 'hero', ['1048,306,001,-,-,0,306', '1048,399,001,-,-,0,306', '1048,399,001,399+306,-,0,306', '1099,306,001,-,-,0,306', '1057,502,001,-,-,0,502', '1025,004,001,-,-,0,004', '1048,306,001,-,-,0,-', '1048,306,001,-,-,0,~', '1011,306,001,-,-,0,306',
                    '1048,306,001,-,-,0,306;1057,502,001,-,-,0,502;1025,004,001,-,-,0,004', '1048,306,001,-,-,0,306;1048,306,001,-,-,0,306']),
 ('hero', 'empty', ['1048,306,001,-,-,0,306']),
 ('item', 'item', ['1048,306,001,-,-,0,-', '1048,399,001,-,-,0,399', '1048,399,001,-,-,0,306', '1048,399,001,399+306,-,0,306', '1048,306,001,-,-,0,306', '1099,306,001,-,-,0,-', '1048,399,001,-,-,0,-', '1048,306,001,-,-,0,~']),
 ('item', 'item2', ['1025,004,001,-,-,0,-', '1025,005,001,-,-,0,005', '1025,004,001,-,-,0,004', '1048,306,001,-,-,0,-']),
 ('item', 'item3', ['1048,306,001,-,-,0,-', '1048,399,001,-,-,0,-']), ('item', 'empty', ['1048,306,001,-,-,0,-']),
]
FN = dict(files=lambda o, d, r, lg: mr.build_anim_files(o, d, os.path.join(OUT, 'vfiles'), r, lg), mvp=mr.build_mvp_table, skin=mr.build_skin_table, voice=mr.build_voice_table, hero=mr.build_hero_table, item=mr.build_item_table)
def tree(root):
    out = []
    for dp, _, fs in os.walk(root):
        for f in fs:
            p = os.path.join(dp, f); b = open(p, 'rb').read(); out.append((os.path.relpath(p, root).replace(os.sep, '/'), len(b), fnv(b)))
    return sorted(out)
L = []
for fn, d, recs in SC:
    for rs in recs:
        records = [rec(x) for x in rs.split(';')]; out = os.path.join(_real(dir=SCRATCH), "o"); buf = io.StringIO(); err = ''
        try:
            with contextlib.redirect_stdout(buf): n = FN[fn](out, os.path.join(OUT, d), records, print)
        except Exception as e: n = -1; err = '%s' % type(e).__name__
        L.append('T\t%s\t%s\t%s' % (fn, d, rs)); L.append('R\t%d\t%s' % (n, err))
        for l in buf.getvalue().split('\n'):
            if l: L.append('L\t' + l)
        if os.path.isdir(out):
            for rel, n_, h in tree(out): L.append('F\t%s\t%d\t%s' % (rel, n_, h))
for skin in ('502', '504', '505', '506', '507', '508', '300', '509', '999', '001'):
    mr._FAMILY = None; L.append('C\tv9\t1014\t%s\t%s' % (skin, ','.join(mr.mvp_chain(os.path.join(OUT, 'v9'), '1014', skin))))
for ch, skin in (('1016', '505'), ('1016', '303'), ('1015', '804'), ('9999', '301')): L.append('C\tv9\t%s\t%s\t%s' % (ch, skin, ','.join(mr.mvp_chain(os.path.join(OUT, 'v9'), ch, skin))))
open(os.path.join(OUT, 'golden.txt'), 'w').write('\n'.join(L) + '\n')
print(len(L), 'lines'); n0 = sum(1 for l in L if l.startswith('R\t0')); print('zero-result:', n0, 'of', sum(1 for l in L if l.startswith('R\t')))
