"""Original engine vs new engine: default-skin builds must be byte-identical. Also exercises replacing a non-default skin."""
import sys, os, tempfile, argparse, importlib.util, hashlib, shutil
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import synth

def load(path, name):
    spec = importlib.util.spec_from_file_location(name, path); m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m); return m

def tree(root):
    out = {}
    for dp, _, fs in os.walk(root):
        for f in fs:
            p = os.path.join(dp, f); out[os.path.relpath(p, root)] = hashlib.sha1(open(p, 'rb').read()).hexdigest()
    return out

def ns(van, out, **kw):
    d = dict(char='9999', new_skin='302', vanilla=van, out=out, ids=None, no_sfx=False, sfx_skin=None, replace='child,show,like')
    d.update(kw); return argparse.Namespace(**d)

def main():
    new = load(os.path.join(HERE, '..', 'engine', 'mrswap.py'), 'mr_new')
    old = load(os.environ.get('ORIG_ENGINE', os.path.join(HERE, '..', '..', 'orig', 'engine', 'mrswap.py')), 'mr_old')
    van = tempfile.mkdtemp(); synth.make_vanilla(van)
    fails = 0
    for label, kw in [('same sounds', {}), ('sfx from 301', dict(sfx_skin='301')), ('sfx default', dict(sfx_skin='default')), ('no sfx', dict(no_sfx=True)),
                      ('replace child only', dict(replace='child')), ('skin 301 as new', dict(new_skin='301'))]:
        outs = {}
        for tag, eng in (('old', old), ('new', new)):
            o = tempfile.mkdtemp(); o = os.path.join(o, 'mod')
            logs = []; ok = eng.scratch_build(ns(van, o, **kw), logs.append); outs[tag] = (ok, tree(o), logs)
        same = outs['old'][1] == outs['new'][1] and outs['old'][0] == outs['new'][0] and outs['old'][2] == outs['new'][2]
        print('%-20s files=%-3d ok=%s  identical to original: %s' % (label, len(outs['new'][1]), outs['new'][0], same))
        if not same:
            fails += 1
            a, b = outs['old'][1], outs['new'][1]
            print('   only old:', sorted(set(a) - set(b))[:5], 'only new:', sorted(set(b) - set(a))[:5], 'diff:', [k for k in a if k in b and a[k] != b[k]][:5])
            for x, y in zip(outs['old'][2], outs['new'][2]):
                if x != y: print('   log old:', x, '\n   log new:', y); break
    # ---- replacing a NON-default skin
    for label, kw in [('target 302 <- 303', dict(new_skin='303', target='302')), ('target 302 <- 301, sfx 301', dict(new_skin='301', target='302')),
                      ('target 302 <- 303, sfx default', dict(new_skin='303', target='302', sfx_skin='default')),
                      ('target 301 <- 302, sfx 302', dict(new_skin='302', target='301'))]:
        o = os.path.join(tempfile.mkdtemp(), 'mod'); logs = []
        ok = new.scratch_build(ns(van, o, **kw), logs.append); t = tree(o)
        print('%-30s ok=%s files=%s' % (label, ok, sorted(t)))
        print('   ' + '\n   '.join(logs))
        T = kw['target']
        if not ok: fails += 1
        want = {'%s/Marvel/Content/Marvel/Characters/9999/9999%s/9999%s_%sBP.uasset' % ('', T, T, k) for k in ('Child', 'Show', 'Like')}
        want = {os.path.normpath(w.lstrip('/')) for w in want}
        if not want <= set(t): print('   MISSING', want - set(t)); fails += 1
        if any('001' in k and 'Animations' not in k for k in t): print('   unexpected default files', [k for k in t if '001' in k and 'Animations' not in k]); fails += 1
        if any('BQ' in k for k in t): print('   unexpected BQ files'); fails += 1
    # ---- preflight sanity
    info = new.analyze_folder(van)
    for tgt, nw in (('001', '302'), ('302', '303'), ('302', '302'), ('999', '303')):
        print('preflight target', tgt, 'new', nw, new.preflight(info, '9999', nw, 'same', tgt))
    print('FAILURES:', fails); sys.exit(1 if fails else 0)
main()
