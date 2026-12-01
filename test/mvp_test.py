import os, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'engine'))
import mrswap as M
S, D = '1011300', '1011001'
src = ['Marvel/Content/Marvel/Characters/1011/%s/Animations/Mvp/LS_%s301_MVP.uasset' % (S, S), 'Marvel/Content/Marvel/Characters/1011/%s/Animations/Mvp/LS_%s305_MVP.uasset' % (S, S),
       'Marvel/Content/Marvel/VFX/Textures/MVP/LastFrame/1011/T_MVP_%s.uasset' % S]
dst = ['Marvel/Content/Marvel/Characters/1011/%s/Animations/MVP/LS_%s301_MVP.uasset' % (D, D), 'Marvel/Content/Marvel/VFX/Textures/MVP/LastFrame/1011/T_MVP_%s.uasset' % D]
pairs, note = M.mvp_plan(src, dst, S, D)
assert len(pairs) == 2, pairs          # 305 has no counterpart on the default skin -> left out
assert pairs[0][1].endswith('1011001/Animations/Mvp/LS_1011001301_MVP.uasset'), pairs
assert pairs[1][1].endswith('T_MVP_1011001.uasset') and 'left out' in note, (pairs, note)
src2 = ['x/Mvp/LS_%s303_MVP.uasset' % S]; dst2 = ['x/Mvp/LS_%s301_MVP.uasset' % D]
assert M.mvp_plan(src2, dst2, S, D)[0][0][1].endswith('LS_1011001301_MVP.uasset')      # 303 -> 301
assert M.mvp_plan(src, [], S, D)[0] == []
print('mvp ok')

# end to end on synthetic assets: renamed package/leaf names, shared names untouched, extras (.ubulk) copied
import synth, shutil
t = tempfile.mkdtemp(); out = tempfile.mkdtemp()
def mk(sid, var, sub='Animations/Mvp'):
    rel = 'Marvel/Content/Marvel/Characters/1011/%s/%s/LS_%s%s_MVP' % (sid, sub, sid, var)
    pkg = '/Game/' + rel[len('Marvel/Content/'):]
    names = [pkg, 'LS_%s%s_MVP' % (sid, var), 'LS_%s%s_MVP_C' % (sid, var), '/Game/Marvel/VFX/Particles/Characters/1011/Mvp/NS_Shared', '/Game/Marvel/Characters/1011/%s/%s_ShowBP' % (sid, sid)]
    ua = synth.build_uasset(pkg, names, [], [dict(cls=0, name=1)], seed=5)
    p = os.path.join(t, rel); os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p + '.uasset', 'wb').write(ua); open(p + '.uexp', 'wb').write(b'U' * 32); open(p + '.ubulk', 'wb').write(b'B' * 8)
mk('1011300', '301'); mk('1011001', '301', 'Animations/MVP')
assert M.swap_mvp(out, t, '1011', '300', '001') == 1
f = os.path.join(out, 'Marvel/Content/Marvel/Characters/1011/1011001/Animations/Mvp/LS_1011001301_MVP')
assert os.path.exists(f + '.uexp') and os.path.exists(f + '.ubulk')
b, h = M.parse(f + '.uasset'); nm = h['names']
assert h['pkgname'].endswith('/1011001/Animations/Mvp/LS_1011001301_MVP'), h['pkgname']
assert 'LS_1011001301_MVP_C' in nm and '/Game/Marvel/VFX/Particles/Characters/1011/Mvp/NS_Shared' in nm and '/Game/Marvel/Characters/1011/1011300/1011300_ShowBP' in nm, nm
print('mvp e2e ok')

# full scene: skin 306 (recolor) plays scene 1048301306 owned by skin 301; target = default skin 1048001 (number 301)
t2 = tempfile.mkdtemp()
def touch(rel):
    p = os.path.join(t2, rel); os.makedirs(os.path.dirname(p), exist_ok=True); open(p, 'wb').write(b'x')
C = 'Marvel/Content/Marvel/'
for r in ['Characters/1048/1048306/Animations/Mvp/LS_1048306301_MVP.uasset', 'Characters/1048/1048306/Animations/Mvp/LS_1048306306_MVP.uasset',
          'Characters/1048/1048301/Animations/Mvp/LS_1048301301_MVP.uasset', 'Characters/1048/1048301/Animations/Mvp/LS_1048301306_MVP.uasset', 'Characters/1048/1048301/Animations/Mvp/MVP_1048301301.uasset', 'Characters/1048/1048301/Animations/Mvp/MVP_1048301306.uasset',
          'Characters/1048/1048301/Animations/Mvp/WP/WP_1048301306_1048301_Car01_01.uasset', 'Environment/MVP/1048/1048301306/Material/MI_1048301306_01.uasset', 'Environment/MVP/1048/1048301306/Material/MI_1048301306_01.uexp',
          'Maps/MVP/1048301306/MVP_1048301306.umap', 'VFX/Textures/MVP/LastFrame/1048/T_MVP_1048306.uasset', 'VFX/Materials/MVP/1048/MI_MVP_1048306_PP.uasset', 'VFX/Particles/Characters/1048/Mvp/1048301/NS_1048306_MVP_Object_05.uasset',
          'Characters/1048/1048001/Animations/Mvp/LS_1048001301_MVP.uasset', 'Characters/1048/1048001/Animations/Mvp/MVP_1048001301.uasset']:
    touch(C + r)
pairs, note, alias = M.mvp_scene_plan(t2, '1048', '1048306', '1048001')
d = {o.replace(C, ''): n.replace(C, '') for o, n in pairs}
assert d['Characters/1048/1048306/Animations/Mvp/LS_1048306306_MVP.uasset'] == 'Characters/1048/1048001/Animations/Mvp/LS_1048001301_MVP.uasset', d
assert d['Characters/1048/1048301/Animations/Mvp/MVP_1048301306.uasset'] == 'Characters/1048/1048001/Animations/Mvp/MVP_1048001301.uasset'
assert d['Characters/1048/1048301/Animations/Mvp/WP/WP_1048301306_1048301_Car01_01.uasset'] == 'Characters/1048/1048001/Animations/Mvp/WP/WP_1048001301_1048001_Car01_01.uasset'
assert d['VFX/Textures/MVP/LastFrame/1048/T_MVP_1048306.uasset'].endswith('T_MVP_1048001.uasset') and d['VFX/Particles/Characters/1048/Mvp/1048301/NS_1048306_MVP_Object_05.uasset'].endswith('NS_1048001_MVP_Object_05.uasset')
assert not any('1048306301' in o or 'LS_1048301' in o or 'MVP_1048301301' in o for o in d), d      # the skin's other number and the owner's own 301 files stay out
assert any(a_[0].endswith('LS_1048301306_MVP.uasset') for a_ in alias), alias                      # owner's sequence loses to the skin's own, but references to it are renamed
print('mvp scene ok')

assert not any('/Environment/' in o or '/Maps/' in o or '/Scene/BG_' in o for o in d), d                      # the background is not copied
assert not any(('/Environment/' in o or '/Maps/' in o or '/Scene/BG_' in o) for o, _ in alias), alias        # and not renamed in references either
print('mvp no background ok')

# a sequence made with the Python tool keeps its Python director (the plain one lacks functions like ResolveToShowCamera)
t3 = tempfile.mkdtemp(); out3 = tempfile.mkdtemp()
PYP = '/Script/UnrealEnginePython/subclassing/ui/panel/Heroes/PyShowActorLevelSequenceDirector'
rel = 'Marvel/Content/Marvel/Characters/1011/1011300/Animations/Mvp/LS_1011300301_MVP'; pkg = '/Game/' + rel[len('Marvel/Content/'):]
names = [pkg, 'LS_1011300301_MVP', 'LS_1011300301_MVP_C', PYP, 'PyShowActorLevelSequenceDirector', 'Default__PyShowActorLevelSequenceDirector', '/Script/LevelSequence']
ua = synth.build_uasset(pkg, names, [], [dict(cls=0, name=1)], seed=5)
p = os.path.join(t3, rel); os.makedirs(os.path.dirname(p), exist_ok=True); open(p + '.uasset', 'wb').write(ua); open(p + '.uexp', 'wb').write(b'U' * 32)
rel2 = rel.replace('1011300', '1011001'); pkg2 = '/Game/' + rel2[len('Marvel/Content/'):]
p = os.path.join(t3, rel2); os.makedirs(os.path.dirname(p), exist_ok=True); open(p + '.uasset', 'wb').write(synth.build_uasset(pkg2, [pkg2, 'LS_1011001301_MVP'], [], [dict(cls=0, name=1)], seed=5)); open(p + '.uexp', 'wb').write(b'U' * 32)
logs = []
assert M.swap_mvp(out3, t3, '1011', '300', '001', logs.append) == 1, logs      # the plain 301 scene with a Python director plays in the default's own map: copied
t5 = tempfile.mkdtemp(); out5 = tempfile.mkdtemp()
rel5 = rel.replace('301_MVP', '309_MVP'); pkg5 = '/Game/' + rel5[len('Marvel/Content/'):]
ua5 = synth.build_uasset(pkg5, [pkg5, 'LS_1011300309_MVP', 'LS_1011300309_MVP_C', PYP, 'PyShowActorLevelSequenceDirector', 'Default__PyShowActorLevelSequenceDirector', '/Script/LevelSequence'], [], [dict(cls=0, name=1)], seed=5)
p = os.path.join(t5, rel5); os.makedirs(os.path.dirname(p), exist_ok=True); open(p + '.uasset', 'wb').write(ua5); open(p + '.uexp', 'wb').write(b'U' * 32)
p = os.path.join(t5, rel2); os.makedirs(os.path.dirname(p), exist_ok=True); open(p + '.uasset', 'wb').write(synth.build_uasset(pkg2, [pkg2, 'LS_1011001301_MVP'], [], [dict(cls=0, name=1)], seed=5)); open(p + '.uexp', 'wb').write(b'U' * 32)
logs5 = []
assert M.swap_mvp(out5, t5, '1011', '300', '001', logs5.append) == 0 and 'left unchanged' in logs5[-1], logs5      # special scene (309) run by Python without its own BG asset: skipped
bg = 'Marvel/Content/Marvel/Characters/1011/1011300/Animations/Mvp/Scene/BG_1011300301_MVP'; bgp = '/Game/' + bg[len('Marvel/Content/'):]
p = os.path.join(t3, bg); os.makedirs(os.path.dirname(p), exist_ok=True); open(p + '.uasset', 'wb').write(synth.build_uasset(bgp, [bgp, 'BG_1011300301_MVP'], [], [dict(cls=0, name=1)], seed=5)); open(p + '.uexp', 'wb').write(b'U' * 32)
logs = []
assert M.swap_mvp(out3, t3, '1011', '300', '001', logs.append) == 2, logs
b, h = M.parse(os.path.join(out3, 'Marvel/Content/Marvel/Characters/1011/1011001/Animations/Mvp/LS_1011001301_MVP.uasset'))
assert any('PyShowActorLevelSequenceDirector' in x for x in h['names']) and not any(x == 'LevelSequenceDirector' for x in h['names']), h['names']
print('mvp python director ok')
