"""Default-skin swap with other skins following the swap: no BQ copies, no re-pointed skins; the normal mode still makes them."""
import sys, os, tempfile, argparse, importlib.util
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import synth
spec = importlib.util.spec_from_file_location('mr', os.path.join(HERE, '..', 'engine', 'mrswap.py')); mr = importlib.util.module_from_spec(spec); spec.loader.exec_module(mr)
van = tempfile.mkdtemp(); synth.make_vanilla(van)
def run(follow):
    o = os.path.join(tempfile.mkdtemp(), 'mod'); logs = []
    a = argparse.Namespace(char='9999', new_skin='302', vanilla=van, out=o, ids=None, no_sfx=False, sfx_skin=None, replace='child,show,like', target='001', follow=follow)
    ok = mr.scratch_build(a, logs.append); fl = [os.path.relpath(os.path.join(d, f), o) for d, _, fs in os.walk(o) for f in fs]
    print("\n".join(l for l in logs if "!!" in l or "check" in l or "PROBLEM" in l)) if not ok else None; return ok, fl
ok0, f0 = run(False); ok1, f1 = run(True)
bq0 = [f for f in f0 if 'BQ' in f]; oth0 = [f for f in f0 if '9999301' in f or '9999303' in f]
bq1 = [f for f in f1 if 'BQ' in f]; oth1 = [f for f in f1 if '9999301' in f or '9999303' in f]
print('normal:', ok0, len(bq0), 'BQ', len(oth0), 'other-skin files'); print('follow:', ok1, len(bq1), 'BQ', len(oth1), 'other-skin files')
assert ok0 and ok1 and bq0 and oth0 and bq1 and not oth1, 'follow mode wrong'
print('ok')
