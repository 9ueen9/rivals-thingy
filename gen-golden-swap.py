"""Skin Swap golden files: builds small synthetic vanilla folders (tests/swap/<variant>/), runs the Python engine (engine/mrswap.py) on them
and writes what it did (log, files, scan, preflight) to tests/swap/golden.txt. Rust (`cargo test --test swap_golden`) must do the same."""
import sys, os, io, shutil, struct, argparse, importlib.util, contextlib, tempfile
ROOT = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(ROOT, 'test'))
import synth
spec = importlib.util.spec_from_file_location('mr', os.path.join(ROOT, 'engine', 'mrswap.py')); mr = importlib.util.module_from_spec(spec); spec.loader.exec_module(mr)
OUT = os.path.join(ROOT, 'crates/rms-core/tests/swap')

def fnv(b):
    h = 0xcbf29ce484222325
    for x in b: h = ((h ^ x) * 0x100000001b3) & 0xffffffffffffffff
    return '%016x' % h

def put(van, char, rel, ua, ux):
    d = os.path.join(van, 'Marvel', 'Content', 'Marvel', 'Characters', char, *rel[:-1]); os.makedirs(d, exist_ok=True)
    open(os.path.join(d, rel[-1] + '.uasset'), 'wb').write(ua); open(os.path.join(d, rel[-1] + '.uexp'), 'wb').write(ux)

def gas_table(char, skin, rows):
    """rows: [(row name, event, package path)] -> a MarvelGAS DataTable the engine can read (row key, then one AkAudioEvent import reference)"""
    pkg = '/MarvelGAS/Marvel/Characters/%s/%s001/%s%s_GAS_SoundTable' % (char, char, char, skin)
    names = [pkg, '%s%s_GAS_SoundTable' % (char, skin), '/Script/CoreUObject', 'Package', 'Class', '/Script/Wwise', 'AkAudioEvent']
    for r, ev, pk in rows: names += [r, ev, pk]
    nm = {n: i for i, n in enumerate(names)}
    imps = []; u = b'\0' * 16
    for r, ev, pk in rows:
        imps.append(dict(cp=2, cn=3, outer=0, on=nm[pk])); imps.append(dict(cp=5, cn=6, outer=-len(imps), on=nm[ev]))
        u += struct.pack('<ii', nm[r], 0) + b'\x80\x1f\x40' + b'\0' * 9 + struct.pack('<i', -len(imps)) + b'\x01\x01\x01' + b'\0' * 9
    ua = synth.build_uasset(pkg, names, imps, [dict(cls=0, name=1)], seed=int(skin) % 997 + 5)
    return ua, u + b'\0\0\0\0'

def snd_with(char, skin, extra_names, namesref, num_in_data=None):
    S = char + skin; pkg = '/Game/Marvel/Characters/%s/%s/%s_SoundTable' % (char, S, S)
    names = [pkg, S + '_SoundTable', 'sfx_%s_hit' % S] + list(extra_names)
    u = b'UEXPSND' + S.encode() + b'\0' * 16
    if num_in_data is not None: u += struct.pack('<i', num_in_data) + b'\0' * 8
    ua = bytearray(synth.build_uasset(pkg, names, [], [dict(cls=0, name=1)], namesref=namesref, seed=int(S) % 7919))
    tf = tempfile.mktemp(); open(tf, 'wb').write(bytes(ua)); _, hh = mr.parse(tf); os.remove(tf); hdr, expoff = hh['hdrsize'], hh['expoff']
    struct.pack_into('<q', ua, expoff + 28, len(u)); struct.pack_into('<q', ua, expoff + 36, hdr)     # the export covers the whole .uexp
    return bytes(ua), u

def cp_as(van, char, skin, frm, to, mod=None):
    for ext in ('.uasset', '.uexp'):
        for dp, _, fs in os.walk(van):
            if (char + skin + '_' + frm + ext) in fs:
                shutil.copy(os.path.join(dp, char + skin + '_' + frm + ext), os.path.join(dp, char + skin + '_' + to + ext)); break

def build_variants():
    V = {}
    def mk(name, **kw):
        d = os.path.join(OUT, name)
        if os.path.exists(d): shutil.rmtree(d)
        os.makedirs(d); return d
    d = mk('v1'); synth.make_vanilla(d); V['v1'] = d                                   # char 9999: skins 301 302 303, sound tables 301 302, animation sounds 1/301/302
    d = mk('v2'); synth.make_vanilla(d)                                                 # + summoned actors and a sub folder (Hela style)
    for sk in ('001', '302'): cp_as(d, '9999', sk, 'ChildBP', 'PhantomSummoned_ChildBP')
    for sk in ('001', '302'):
        for ext in ('.uasset', '.uexp'):
            for dp, _, fs in os.walk(d):
                if '9999%s_ChildBP%s' % (sk, ext) in fs and 'CrowStorm' not in dp:
                    nd = os.path.join(dp, 'CrowStorm'); os.makedirs(nd, exist_ok=True); shutil.copy(os.path.join(dp, '9999%s_ChildBP%s' % (sk, ext)), os.path.join(nd, '9999%s_CrowStorm_ChildActor_BP%s' % (sk, ext))); break
    V['v2'] = d
    d = mk('v3'); synth.make_vanilla(d); V['v3'] = d                                   # skin 303 has no PhantomSummoned but the default does (lost)
    for dp, _, fs in os.walk(d): pass
    cp_as(d, '9999', '001', 'ChildBP', 'PhantomSummoned_ChildBP')
    d = mk('v4'); synth.make_vanilla(d, anims=False); V['v4'] = d                      # no animation files at all
    d = mk('v5'); synth.make_vanilla(d, char='1014', skins=('300', '501'), snd=('300', '501'))     # Punisher: team-up GAS tables
    ev = lambda sk, w: 'sfx_1014%s_c_sp2_left_%s_shoot_play' % (sk, w)
    pk = lambda e: '/Game/Marvel/Audio/Wwise/Event/' + e
    for sk, src in (('001', '001'), ('300', '300'), ('501', '501')):
        rows = [('10147001', 'sfx_1014001_shared_a', pk('sfx_1014001_shared_a')), ('10147005', ev(sk, 'ar'), pk(ev(sk, 'ar'))), ('10147006', ev(sk, 'sg'), pk(ev(sk, 'sg'))), ('10147002', 'sfx_1014001_shared_b', pk('sfx_1014001_shared_b'))]
        ua, ux = gas_table('1014', sk, rows)
        if sk == '001' and False: continue
        dd = os.path.join(d, 'Marvel', 'Plugins', 'MarvelGAS', 'Content', 'Marvel', 'Characters', '1014', '1014001'); os.makedirs(dd, exist_ok=True)
        open(os.path.join(dd, '1014%s_GAS_SoundTable.uasset' % sk), 'wb').write(ua); open(os.path.join(dd, '1014%s_GAS_SoundTable.uexp' % sk), 'wb').write(ux)
    # animation sounds tagged 1 / 300 / 501
    ua, ux = synth.anim_asset('1014', 'AS_Fire', [1, 1, 300, 300, 501, 501]); put(d, '1014', ['1014001', 'Weapons', 'AS_Fire'], ua, ux); V['v5'] = d
    d = mk('v6'); synth.make_vanilla(d, char='1014', skins=('300', '501'), snd=('300', '501'), anims=False)   # Punisher without the default's own GAS table (built from the skin's)
    for sk in ('300', '501'):
        rows = [('10147001', 'sfx_1014001_shared_a', pk('sfx_1014001_shared_a')), ('10147005', ev(sk, 'ar'), pk(ev(sk, 'ar'))), ('10147006', ev(sk, 'sg'), pk(ev(sk, 'sg')))]
        ua, ux = gas_table('1014', sk, rows); dd = os.path.join(d, 'x', 'gas'); os.makedirs(dd, exist_ok=True)
        open(os.path.join(dd, '1014%s_GAS_SoundTable.uasset' % sk), 'wb').write(ua); open(os.path.join(dd, '1014%s_GAS_SoundTable.uexp' % sk), 'wb').write(ux)
    V['v6'] = d
    # sound tables whose rename collides with an existing name: dropped duplicate (header part) and merged placeholder (export-data part)
    d = mk('v7'); synth.make_vanilla(d, char='9998', skins=('301', '302', '303'), snd=())
    ua, ux = snd_with('9998', '301', ['9998001_SoundTable'], namesref=3); put(d, '9998', ['9998301', '9998301_SoundTable'], ua, ux)
    ua, ux = snd_with('9998', '302', ['x', '9998001_SoundTable', '9998001_SoundTable'], namesref=5, num_in_data=4); put(d, '9998', ['9998302', '9998302_SoundTable'], ua, ux)
    ua, ux = snd_with('9998', '303', ['y'], namesref=4); put(d, '9998', ['9998303', '9998303_SoundTable'], ua, ux); V['v7'] = d
    # animation sound notifies in every tag layout, at the edges of the valid skin range
    d = mk('v8'); synth.make_vanilla(d, char='9997', skins=('301', '302', '899', '100'), snd=(), anims=False)
    def anim2(name, pairs):
        ua, _ = synth.anim_asset('9997', name, [1] * len(pairs)); u = b'\0' * 16
        for i, (a, b) in enumerate(pairs): u += struct.pack('<iii', 5, 0, i + 2) + b'\0' * 8 + b'\x80\x03\x01\x80\x03\x01' + struct.pack('<ii', a, b) + b'\0' * 12
        return ua, u
    ua, ux = anim2('AS_A', [(1, 0), (1, 0), (301, 0), (301, 0), (899, 0), (899, 0), (100, 0), (100, 0), (5, 302), (5, 302), (2, 0), (1, 302), (99, 0), (900, 0), (3, 0)]); put(d, '9997', ['9997001', 'Animations', 'AS_A'], ua, ux)
    ua, ux = anim2('AS_B', [(1, 0), (1, 0), (1, 0), (302, 0)]); put(d, '9997', ['9997001', 'Weapons', 'AS_B'], ua, ux)       # default has more entries than the skin: left unchanged
    V['v8'] = d
    # 00x skins WITH a SoundTable: their sounds inside the animations are tagged with the same costume's 5xx number (002 = Lady Loki = 502); 004 has none, so it never borrows 504's
    d = mk('v9'); synth.make_vanilla(d, char='9996', skins=('002', '502', '301', '004', '504'), snd=('002',), anims=False)
    def anim3(name, tags, extra=()):
        ua, _ = synth.anim_asset('9996', name, [1] * len(tags), extra); u = b'\0' * 16
        for i, a in enumerate(tags): u += struct.pack('<iii', 5, 0, i + 2) + b'\0' * 8 + b'\x80\x03\x01\x80\x03\x01' + (struct.pack('<ii', 7, a) if 1 < a < 100 else struct.pack('<ii', a, 0)) + b'\0' * 12
        return ua, u
    ua, ux = anim3('AS_Walk', [1, 1, 502, 502, 504, 504, 301, 301]); put(d, '9996', ['9996001', 'Animations', 'AS_Walk'], ua, ux)
    ua, ux = anim3('AS_Melee', [1, 1, 1, 502], ('vo_99960_breath_v_play', 'vo_99961_breath_v_play')); put(d, '9996', ['9996001', 'Animations', 'AS_Melee'], ua, ux)          # default has more entries than the 502 skin: left unchanged
    ua, ux = anim3('AS_Mixed', [1, 1, 2, 2, 502, 502]); put(d, '9996', ['9996001', 'Weapons', 'AS_Mixed'], ua, ux)       # a real tag 2 wins over the 5xx one
    # the costume (502) has animations of its own: its sound notifies are tagged 1 (the male default's) and 502 (hers) - they get the same treatment; 002's lobby animations too (tag 2)
    ua, ux = anim3('AS_Melee', [1, 1, 502, 502], ('vo_99961_breath_v_play',)); put(d, '9996', ['9996502', 'Animations', 'AS_Melee'], ua, ux)
    ua, ux = anim3('AS_Walk', [1, 502]); put(d, '9996', ['9996502', 'Animations', 'Sub', 'AS_Walk'], ua, ux)
    ua, ux = anim3('AS_Guard', [1, 1, 1, 502]); put(d, '9996', ['9996502', 'Weapons', 'AS_Guard'], ua, ux)               # more default entries than hers: left unchanged
    ua, ux = anim3('AS_Plain', [1, 1]); put(d, '9996', ['9996502', 'Animations', 'AS_Plain'], ua, ux)                       # nothing of hers in it: not written
    ua, ux = anim3('AS_Show', [1, 2]); put(d, '9996', ['9996002', 'Animations', 'AS_Show'], ua, ux)
    # breathing notifies (class AN_AkEventBreath) of the costume the chosen skin speaks with: tag 502 (Lady Loki) while the chosen skin is 504, which has none of its own
    def anim4(name, entries, extra=()):
        pkg = '/Game/Marvel/Characters/9996/9996001/Animations/%s' % name
        names = [pkg, name, '/Script/CoreUObject', 'Package', 'Class', 'AN_AkEvent', '/Script/Wwise', 'AN_AkEventBreath'] + list(extra)
        imps = [dict(cp=2, cn=3, outer=0, on=6), dict(cp=2, cn=4, outer=-1, on=5), dict(cp=2, cn=4, outer=-1, on=7)]
        exps = [dict(cls=-2, name=1)] + [dict(cls=(-3 if c == 'AN_AkEventBreath' else -2), name=5, sup=0, outer=0) for c, _ in entries]
        ua = synth.build_uasset(pkg, names, imps, exps, namesref=0, seed=sum(map(ord, name))); u = b'\0' * 16
        for i, (c, a) in enumerate(entries): u += struct.pack('<iii', 5, 0, i + 2) + b'\0' * 8 + b'\x80\x03\x01\x80\x03\x01' + struct.pack('<ii', a, 0) + b'\0' * 12
        return ua, u
    ua, ux = anim4('AS_Vo', [('AN_AkEventBreath', 1), ('AN_AkEventBreath', 502), ('AN_AkEvent', 1), ('AN_AkEvent', 504)], ('vo_99960_breath_v_play', 'vo_99961_breath_v_play')); put(d, '9996', ['9996001', 'Animations', 'AS_Vo'], ua, ux)
    ua, ux = anim4('AS_Vo3', [('AN_AkEventBreath', 1), ('AN_AkEventBreath', 502)], ('vo_99961_breath_v_play',)); put(d, '9996', ['9996502', 'Animations', 'AS_Vo3'], ua, ux)
    # breath events: the default's own name (vo_<hero>0_breath_*) in an animation the swapped default plays becomes hers (vo_<hero>1_...) when the name exists
    ua, ux = anim3('AS_Breath', [1, 1], ('AN_AkEventBreath', 'vo_99960_breath_v_play')); put(d, '9996', ['9996001', 'Animations', 'AS_Breath'], ua, ux)          # only the default's breath: becomes hers
    ua, ux = anim3('AS_Odd', [1], ('AN_AkEventBreath', 'vo_99960_breath_odd_play')); put(d, '9996', ['9996001', 'Animations', 'AS_Odd'], ua, ux)                 # no female twin anywhere: left unchanged
    ua, ux = anim3('AS_Share', [1, 301], ('AN_AkEventBreath', 'vo_99960_breath_v_play')); put(d, '9996', ['9996001', 'Weapons', 'AS_Share'], ua, ux)             # holds another skin's sounds too: left unchanged
    ua, ux = anim3('AS_Land', [1, 1], ('AN_AkEventBreath', 'vo_99960_breath_jump_play')); put(d, '9996', ['9996502', 'Animations', 'AS_Land'], ua, ux)           # the costume's own, named with the default's voice
    ua, ux = anim3('AS_Jump', [502], ('vo_99961_breath_jump_play',)); put(d, '9996', ['9996502', 'Animations', 'AS_Jump'], ua, ux)                               # holds the female twin of AS_Land's name
    for k in ('Child', 'Show', 'Like'):                                                                                  # 004 is a recolor of 002: its Blueprints derive from 002's (the build log names what both refer to)
        ua, ux = synth.bp_pair('9996', '004', k, parent_skin='002'); put(d, '9996', ['9996004', '9996004_%sBP' % k], ua, ux)
    V['v9'] = d
    # ids lists in both formats
    for name, ch, skins in (('v1', '9999', ('001', '301', '302', '303', '304')), ('v5', '1014', ('001', '300', '501', '502'))):
        with open(os.path.join(OUT, name + '-ids.md'), 'w') as f:
            f.write('| id | hero | skin id | skin |\n|---|---|---|---|\n')
            for i, s in enumerate(skins): f.write('| %s | Hero %s | %s%s | Skin %s |\n' % (ch if i == 0 else '', ch, ch, s, s))
        with open(os.path.join(OUT, name + '-ids.txt'), 'w') as f:
            for i, s in enumerate(skins): f.write(('%s\tHero %s\t%s%s\tSkin %s\n' % (ch, ch, ch, s, s)) if i == 0 else ('\t\t%s%s\tSkin %s\n' % (ch, s, s)))
            f.write('1015\tOther\t1015001\tDefault\n')
    return V

SCEN = []   # (name, variant, ch, new, target, sfx, no_sfx, replace, follow, ids)
def sc(name, v, ch, new, target='001', sfx=None, no_sfx=False, replace='child,show,like', follow=False, ids=None, voice=None): SCEN.append((name, v, ch, new, target, sfx, no_sfx, replace, follow, ids, voice))
for v in ('v1', 'v2', 'v3', 'v4'):
    sc(v + '-same', v, '9999', '302'); sc(v + '-sfx301', v, '9999', '302', sfx='301'); sc(v + '-sfxdef', v, '9999', '302', sfx='default'); sc(v + '-nosfx', v, '9999', '302', no_sfx=True)
    sc(v + '-child', v, '9999', '302', replace='child'); sc(v + '-none', v, '9999', '302', replace='none'); sc(v + '-new301', v, '9999', '301'); sc(v + '-follow', v, '9999', '302', follow=True)
    sc(v + '-t302from303', v, '9999', '303', target='302'); sc(v + '-t302from301', v, '9999', '301', target='302'); sc(v + '-t302def', v, '9999', '303', target='302', sfx='default'); sc(v + '-t301', v, '9999', '302', target='301')
    sc(v + '-err-same', v, '9999', '302', target='302'); sc(v + '-err-missing', v, '9999', '999'); sc(v + '-err-nosfx', v, '9999', '301', sfx='303'); sc(v + '-new303', v, '9999', '303'); sc(v + '-sfx303ok', v, '9999', '302', sfx='303')
sc('v1-ids-md', 'v1', '9999', '302', ids='v1-ids.md'); sc('v1-ids-txt', 'v1', '9999', '302', ids='v1-ids.txt'); sc('v1-ids-follow', 'v1', '9999', '301', ids='v1-ids.md', follow=True)
for v in ('v5', 'v6'):
    for new in ('300', '501'):
        sc(v + '-' + new, v, '1014', new); sc(v + '-' + new + '-sfx', v, '1014', '300' if new == '501' else '501', sfx=new); sc(v + '-' + new + '-t501', v, '1014', new, target='501' if new != '501' else '300')
    sc(v + '-sfxdef', v, '1014', '300', sfx='default'); sc(v + '-ids', v, '1014', '300', ids='v1-ids.md' if False else None)
sc('v5-ids', 'v5', '1014', '300', ids='v5-ids.md'); sc('v5-t300-on-501', 'v5', '1014', '501', target='300', sfx='300')
for new in ('301', '302', '899', '100'): sc('v8-' + new, 'v8', '9997', new)
sc('v8-t301', 'v8', '9997', '302', target='301'); sc('v8-t100', 'v8', '9997', '899', target='100'); sc('v8-sfx', 'v8', '9997', '301', sfx='899')
for new, sfx, tgt in (('002', None, '001'), ('502', None, '001'), ('301', '002', '001'), ('301', '502', '001'), ('502', '002', '301'), ('002', '502', '001'), ('004', None, '001'), ('301', '004', '001'), ('004', '504', '001')): sc('v9-%s-%s-t%s' % (new, sfx or 'same', tgt), 'v9', '9996', new, target=tgt, sfx=sfx)
sc('v9-004-504-voice502', 'v9', '9996', '004', sfx='504', voice='502'); sc('v9-004-504-voice504', 'v9', '9996', '004', sfx='504', voice='504'); sc('v9-004-002-voice502', 'v9', '9996', '004', sfx='002', voice='502'); sc('v9-004-504-voice-bad', 'v9', '9996', '004', sfx='504', voice='x2')
sc('v7-301', 'v7', '9998', '301'); sc('v7-302', 'v7', '9998', '302'); sc('v7-303', 'v7', '9998', '303'); sc('v7-302-t301', 'v7', '9998', '302', target='301')
PRE = [('same', '302', 'same', '001', False), ('sfx301', '302', '301', '001', False), ('sfxdef', '302', 'default', '001', False), ('t302', '303', 'same', '302', False), ('t302same', '302', 'same', '302', False),
       ('follow', '302', 'same', '001', True), ('missing', '999', 'same', '001', False), ('nosfx', '301', '303', '001', False), ('sfx=target', '301', '302', '302', False), ('tmissing', '301', 'same', '777', False), ('nonew', '', 'same', '001', False), ('300', '300', 'same', '001', False), ('501', '501', '300', '001', False), ('501t', '501', 'same', '300', False)]

def tree(root):
    out = []
    for dp, _, fs in os.walk(root):
        for f in fs:
            p = os.path.join(dp, f); b = open(p, 'rb').read(); out.append((os.path.relpath(p, root).replace(os.sep, '/'), len(b), fnv(b)))
    return sorted(out)

def main():
    V = build_variants(); L = []
    for name, v, ch, new, target, sfx, no_sfx, replace, follow, ids, voice in SCEN:
        out = os.path.join(tempfile.mkdtemp(), 'mod'); buf = io.StringIO()
        a = argparse.Namespace(char=ch, new_skin=new, vanilla=V[v], out=out, ids=os.path.join(OUT, ids) if ids else None, no_sfx=no_sfx, sfx_skin=sfx, voice_skin=voice, replace=replace, target=target, follow=follow)
        mr._SOUND_CACHE.clear(); mr._GAS_CACHE.clear()
        with contextlib.redirect_stdout(buf):
            ok, err = mr.run_scratch(a, print)
        L.append('S\t%s\t%s\t%s\t%s\t%s\t%s\t%d\t%s\t%d\t%s\t%s' % (name, v, ch, new, target, sfx or '-', no_sfx, replace, follow, ids or '-', voice or '-'))
        L.append('R\t%d\t%s' % (ok, err.replace('\n', '\\n') if err.startswith(('the ', 'skin ', 'missing')) else ('~' if err else '')))
        for l in buf.getvalue().split('\n'):
            if l != '' or False: L.append('L\t' + l)
        for rel, n, h in (tree(out) if os.path.isdir(out) else []): L.append('F\t%s\t%d\t%s' % (rel, n, h))
    # scan / analysis / preflight
    for v, ch, ids in (('v9', '9996', None), ('v1', '9999', None), ('v1', '9999', 'v1-ids.md'), ('v1', '9999', 'v1-ids.txt'), ('v2', '9999', None), ('v3', '9999', None), ('v4', '9999', None), ('v5', '1014', 'v5-ids.md'), ('v5', '1014', None), ('v6', '1014', None), ('v7', '9998', None), ('v8', '9997', None)):
        mr._SOUND_CACHE.clear(); mr._GAS_CACHE.clear(); ip = os.path.join(OUT, ids) if ids else None
        info = mr.analyze_folder(V[v], ip)
        L.append('I\t%s\t%s\t%s\t%d\t%d\t%s\t%s' % (v, ch, ids or '-', info['bp_files'], info['tables'], ';'.join('%s=%s' % kv for kv in info['hero_names'].items()), ';'.join('%s=%s' % kv for kv in sorted(info['skin_names'].items()))))
        for c, h in info['heroes'].items():
            L.append('H\t%s\t%s\t%s\t%s\t%s\t%d\t%s\t%s\t%s\t%s' % (c, h['name'], ','.join(h['full']), ';'.join('%s:%s' % (s, '/'.join(m)) for s, m in h['partial'].items()), ','.join(h['tables']), h['default_ok'], ','.join(h['listed']), ','.join(h['missing']), ','.join(h['unlisted']),
                                                                  ';'.join('%s:%s' % (s, '/'.join('%s=%s' % kv for kv in sorted(st.items()))) for s, st in sorted(h['stems'].items()))))
        si = mr.sound_info(V[v], ch); gi = mr.gas_info(V[v], ch); h = info['heroes'].get(ch)
        L.append('Z\t%s\t%d\t%s\t%s\t%s\t%s' % (v, si['assets'], ','.join('%d=%d' % kv for kv in sorted(si['tags'].items())), ','.join(mr.sound_skins(V[v], ch, {(ch, t): 1 for t in (h['tables'] if h else [])})), ','.join(sorted(gi['skins'])), '1' if gi['default'] else '0'))
        for sk, g in sorted(gi['skins'].items()): L.append('G\t%s\t%s\t%s' % (v, sk, ';'.join('%s=%s|%s' % (r, e, p) for r, (e, p) in g['rows'].items())))
        if h:
            for pname, new, sfx, tgt, fol in PRE:
                for lv, t in mr.preflight(info, ch, new, sfx, tgt, fol): L.append('P\t%s\t%s\t%s\t%s\t%s' % (v, ch, pname, lv, t))
    # read_ids on both formats for a hero not in the list, and names
    for f in ('v1-ids.md', 'v1-ids.txt'):
        for c in ('9999', '1015', '0000'): L.append('D\t%s\t%s\t%s' % (f, c, ','.join(mr.read_ids(os.path.join(OUT, f), c))))
    open(os.path.join(OUT, 'golden.txt'), 'w').write('\n'.join(L) + '\n')
    print(len(SCEN), 'scenarios,', len(L), 'lines')
main()
