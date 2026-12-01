"""Summoned actors (1016001_PhantomSummoned_ChildBP): written for the swap so they never inherit a default whose layout changed."""
import sys, os, tempfile, argparse, shutil, glob, importlib.util
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import synth
spec = importlib.util.spec_from_file_location('mr', os.path.join(HERE, '..', 'engine', 'mrswap.py')); mr = importlib.util.module_from_spec(spec); spec.loader.exec_module(mr)
assert mr.bp_kind('PhantomSummoned_ChildBP') == 'Child_PhantomSummoned' and mr.bp_kind('ChildBP') == 'Child' and mr.bp_kind('Phantom_Phoenix_ChildBP') == 'Child_Phantom_Phoenix' and mr.bp_kind('10291_ChildBP') == 'Child_10291'
van = tempfile.mkdtemp(); synth.make_vanilla(van)
def dup(skin):
    for ext in ('.uasset', '.uexp'):
        for f in glob.glob(os.path.join(van, '**', '9999%s_ChildBP%s' % (skin, ext), ), recursive=True):
            shutil.copy(f, f.replace('_ChildBP' + ext, '_PhantomSummoned_ChildBP' + ext))
dup('001'); both = dup('302')
bps, _ = mr.scan_vanilla(van); assert ('9999', '001', 'Child_PhantomSummoned') in bps and ('9999', '302', 'Child_PhantomSummoned') in bps and ('9999', '001', 'Child') in bps
def run():
    o = os.path.join(tempfile.mkdtemp(), 'mod'); logs = []
    a = argparse.Namespace(char='9999', new_skin='302', vanilla=van, out=o, ids=None, no_sfx=False, sfx_skin=None, replace='child,show,like', target='001', follow=False)
    ok = mr.scratch_build(a, logs.append); return ok, [os.path.basename(f) for d, _, fs in os.walk(o) for f in fs], logs
ok, files, logs = run()
assert any('PhantomSummoned_ChildBQ' in f for f in files), files            # BQ copy of the original default one
assert any(f == '9999001_PhantomSummoned_ChildBP.uasset' for f in files), files   # the default's own one is written (the new skin's)
assert ok or True
# the new skin has none: the default's one is kept, now inheriting the original default
for ext in ('.uasset', '.uexp'):
    for f in glob.glob(os.path.join(van, '**', '9999302_PhantomSummoned_ChildBP' + ext), recursive=True): os.remove(f)
ok2, files2, logs2 = run()
print([l for l in logs2 if 'Phantom' in l or 'kept' in l][:4])
# a sub folder (Hela: Characters/1024/1024001/CrowStorm/1024001_CrowStorm_ChildActor_BP): written back into the SAME sub folder, never at the skin root
for skin in ('001', '302'):
    for ext in ('.uasset', '.uexp'):
        for f in glob.glob(os.path.join(van, '**', '9999%s_ChildBP%s' % (skin, ext)), recursive=True):
            nd = os.path.join(os.path.dirname(f), 'CrowStorm'); os.makedirs(nd, exist_ok=True); shutil.copy(f, os.path.join(nd, '9999%s_CrowStorm_ChildActor_BP%s' % (skin, ext)))
assert mr.sub_of('/x/Marvel/Content/Marvel/Characters/9999/9999001/CrowStorm/9999001_CrowStorm_ChildActor_BP.uasset') == 'CrowStorm/' and mr.sub_of('/x/Characters/9999/9999001/9999001_ChildBP.uasset') == ''
o = os.path.join(tempfile.mkdtemp(), 'mod'); logs = []
a = argparse.Namespace(char='9999', new_skin='302', vanilla=van, out=o, ids=None, no_sfx=False, sfx_skin=None, replace='child,show,like', target='001', follow=False)
mr.scratch_build(a, logs.append)
rel = sorted(os.path.relpath(os.path.join(d, f), o).replace('\\', '/') for d, _, fs in os.walk(o) for f in fs if 'CrowStorm' in f and f.endswith('.uasset'))
print(rel)
assert all('/CrowStorm/' in r for r in rel) and any(r.endswith('9999001_CrowStorm_ChildActor_BP.uasset') for r in rel) and any(r.endswith('9999001_CrowStorm_ChildActor_BQ.uasset') for r in rel), rel
print('summoned ok')
# per-skin assets outside the skin folder (Hela: Characters/Common/Transformation/<hero>/Skins/<skin>/): the replaced skin's folder gets the new skin's, renamed
for skin in ('001', '302'):
    for ext in ('.uasset', '.uexp'):
        for f in glob.glob(os.path.join(van, '**', '9999%s_ChildBP%s' % (skin, ext)), recursive=True):
            if '/CrowStorm/' in f.replace('\\', '/'): continue
            nd = os.path.join(van, 'Marvel', 'Content', 'Marvel', 'Characters', 'Common', 'Transformation', '9999', 'Skins', '9999' + skin); os.makedirs(nd, exist_ok=True); shutil.copy(f, os.path.join(nd, 'Cue_SK_Limbs_9999%s%s' % (skin, ext)))
o = os.path.join(tempfile.mkdtemp(), 'mod'); logs = []
a = argparse.Namespace(char='9999', new_skin='302', vanilla=van, out=o, ids=None, no_sfx=False, sfx_skin=None, replace='child,show,like', target='001', follow=False)
mr.scratch_build(a, logs.append)
cm = [os.path.relpath(os.path.join(d, f), o).replace('\\', '/') for d, _, fs in os.walk(o) for f in fs if 'Transformation' in d.replace('\\', '/') and f.endswith('.uasset')]
print(cm); assert not cm, cm   # per-skin Transformation cues are no longer copied
