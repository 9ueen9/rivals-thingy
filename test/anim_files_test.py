"""animation data files: build_anim_files writes the costume's files under the default's names (Loki 004 -> Lady Loki 502)"""
import os, sys, json, tempfile
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(HERE, '..', 'engine')); sys.path.insert(0, HERE)
import mrswap as M, synth
work = tempfile.mkdtemp(); d = os.path.join(work, 't'); van = os.path.join(work, 'van'); os.makedirs(d); os.makedirs(van)
CH = '1016'; G = ('Marvel', 'Content', 'Marvel', 'Characters'); P = M.GAS_ROOT; GPK = '/MarvelGAS/Marvel/Characters'

def asset(root, pkg_root, skin, folder, leaf, folder_in_pkg=None):
    """<leaf> = e.g. 'HeroStateAnimData' (named <S>_<leaf>); the asset also points at the skin's own animation (a name that must stay)"""
    S = CH + skin; nm = '%s_%s' % (S, leaf); sub = folder + '/' if folder else ''
    pkg = '%s/%s/%s/%s%s' % (pkg_root, CH, S, sub, nm)
    names = [pkg, nm, '/Script/CoreUObject', 'Package', 'Class', 'MarvelData', '/Game/Marvel/Characters/%s/%s/Animations/%s_AS_Walk' % (CH, S, S), '%s_AS_Walk' % S]
    ua = synth.build_uasset(pkg, names, [], [dict(cls=0, name=1)], seed=int(S) % 7919 + len(leaf))
    dd = os.path.join(van, *root, CH, S, *([folder] if folder else [])); os.makedirs(dd, exist_ok=True)
    open(os.path.join(dd, nm + '.uasset'), 'wb').write(ua); open(os.path.join(dd, nm + '.uexp'), 'wb').write(b'UEXP' + nm.encode() + b'\0' * 8)
    return os.path.join(dd, nm + '.uasset')
for sk in ('001', '502'):
    for leaf in ('HeroStateAnimData', 'HitAnimData'): asset(G, '/Game/Marvel/Characters', sk, 'AnimationDataAssets', leaf)
    asset(G, '/Game/Marvel/Characters', sk, '', 'AbilityResTable'); asset(P, GPK, sk, '', 'GAS_AbilityResTable')
asset(P, GPK, '506', '', 'GAS_AbilityResTable')                                                       # 506 (a skin made on Lady Loki's costume) has just this one of its own
asset(G, '/Game/Marvel/Characters', '502', 'AnimationDataAssets', 'AimOffsetAnimData_101641')           # the default has no counterpart of this one

def skin(item, voice):
    return {'kind': 'struct', 'name': 'Spec', 'fields': [{'name': 'SkinItemID', 'value': {'kind': 'str', 'value': item}, 'span': [0, 0]},
            {'name': 'VoiceTable', 'value': {'kind': 'soft_object', 'path': '/G/%s_HeroVoice.%s_HeroVoice' % (voice, voice)}, 'span': [0, 20]}]}
row = {'name': CH, 'fields': [{'name': 'SkinSpecs', 'value': {'kind': 'array', 'items': [skin('1016001', '1016001'), skin('1016002', '1016502'), skin('1016004', '1016502'), skin('1016502', '1016502'), skin('1016504', '1016502'), skin('1016506', '1016502')]}, 'span': [0, 0]}]}
json.dump({'names': [], 'exports': [{'serial_offset': 0, 'serial_size': 0, 'data_table': {'rows': [row]}}]}, open(os.path.join(d, 'MarvelHeroSkinTable.json'), 'w'))

def run(tag, rec):
    o = os.path.join(work, tag); lg = []; n = M.build_anim_files(o, d, van, [rec], lg.append); return o, n, lg
base = dict(char=CH, skin='004', sources=['004', '002'], target='001', look=True, lookFiles=True)
o, n, lg = run('o1', base); assert n == 1, lg
assert any('animation data files of skin 1016502' in x and 'HeroStateAnimData' in x and 'AimOffsetAnimData_101641' in x and x.startswith('VOICE skin 1016001 ') for x in lg), lg
dst = os.path.join(o, *G, CH, CH + '001', 'AnimationDataAssets', CH + '001_HeroStateAnimData')
b, h = M.parse(dst + '.uasset'); nms = set(h['names'])
assert h['pkgname'] == '/Game/Marvel/Characters/1016/1016001/AnimationDataAssets/1016001_HeroStateAnimData', h['pkgname']
assert '1016001_HeroStateAnimData' in nms and '1016502_HeroStateAnimData' not in nms, nms
assert '/Game/Marvel/Characters/1016/1016502/Animations/1016502_AS_Walk' in nms and '1016502_AS_Walk' in nms, 'what the file points at stays the costume\'s'
assert open(dst + '.uexp', 'rb').read() == open(os.path.join(van, *G, CH, CH + '502', 'AnimationDataAssets', CH + '502_HeroStateAnimData.uexp'), 'rb').read()
assert os.path.exists(os.path.join(o, *G, CH, CH + '001', CH + '001_AbilityResTable.uasset')) and os.path.exists(os.path.join(o, *P, CH, CH + '001', CH + '001_GAS_AbilityResTable.uasset'))
bg, hg = M.parse(os.path.join(o, *P, CH, CH + '001', CH + '001_GAS_AbilityResTable.uasset')); assert hg['pkgname'] == GPK + '/1016/1016001/1016001_GAS_AbilityResTable', hg['pkgname']
assert not os.path.exists(os.path.join(o, *G, CH, CH + '001', 'AnimationDataAssets', CH + '001_AimOffsetAnimData_101641.uasset')), 'no counterpart in the default: not written'
assert sum(len(f) for _, _, f in os.walk(o)) == 8, 'four assets, each .uasset + .uexp'
o, n, lg = run('o2', dict(base, lookFiles=False)); assert n == 0 and not os.path.exists(o), lg
o, n, lg = run('o3', dict(base, look=False)); assert n == 0 and not os.path.exists(o)
o, n, lg = run('o4', dict(base, skin='002', sources=None)); assert n == 1 and any('skin 1016502' in x for x in lg), lg      # 002's own folder has none: its voice's costume (502) has
o, n, lg = run('o5', dict(base, skin='502', sources=None)); assert n == 1, lg
o, n, lg = run('o8', dict(base, skin='506', sources=['506', '504']))                                                      # file by file: its own GAS table, the costume's (502) for the rest
assert n == 1 and lg == ['VOICE skin 1016001 now has the animation data files of skin 1016506 (GAS_AbilityResTable) and of skin 1016502 (HeroStateAnimData, HitAnimData, AbilityResTable); not in the default skin, left out: AimOffsetAnimData_101641'], lg
bg, hg = M.parse(os.path.join(o, *P, CH, CH + '001', CH + '001_GAS_AbilityResTable.uasset')); assert '1016506_GAS_AbilityResTable' not in set(hg['names']) and '1016001_GAS_AbilityResTable' in set(hg['names'])
assert open(os.path.join(o, *P, CH, CH + '001', CH + '001_GAS_AbilityResTable.uexp'), 'rb').read() == open(os.path.join(van, *P, CH, CH + '506', CH + '506_GAS_AbilityResTable.uexp'), 'rb').read(), 'the GAS table is 506\'s'
assert os.path.exists(os.path.join(o, *G, CH, CH + '001', CH + '001_AbilityResTable.uasset')), 'the rest is the costume\'s'
o, n, lg = run('o6', dict(base, skin='001', sources=None)); assert n == 0 and any('neither' in x for x in lg), lg
o, n, lg = run('o7', dict(base, char='1020')); assert n == 0 and any('no animation data files' in x for x in lg), lg
print('anim files ok')
