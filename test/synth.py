"""Builds a tiny synthetic 'vanilla' folder (legacy .uasset/.uexp with just enough structure for mrswap.py) for tests."""
import os, struct, random

def fstr(s):
    e = s.encode('latin1') + b'\0'; return struct.pack('<i', len(e)) + e

def build_uasset(pkgname, names, imports, exports, namesref=0, seed=1):
    """names: list[str]; imports: [dict(cp, cn, outer, on)] (indices into names); exports: [dict(cls, sup, outer, name)]"""
    rnd = random.Random(seed)
    head_fixed = 28 + 4 + len(fstr(pkgname)) + 4 + 8 + 16 + 16 + 20   # up to the summary tail
    tail_len = 104 + 4
    nameoff = head_fixed + tail_len
    nt = b''.join(fstr(n) + bytes(rnd.randrange(256) for _ in range(4)) for n in names)
    impoff = nameoff + len(nt); expoff = impoff + 32 * len(imports); hdr = expoff + 96 * len(exports)
    b = bytearray()
    b += struct.pack('<7i', *range(7)) + struct.pack('<i', hdr) + fstr(pkgname) + struct.pack('<I', 0)
    b += struct.pack('<ii', len(names), nameoff) + struct.pack('<4i', 0, 0, 0, 0)
    b += struct.pack('<iiii', len(exports), expoff, len(imports), impoff)
    b += b'\0' * 20
    tail = bytearray(tail_len); struct.pack_into('<i', tail, 100, namesref); b += tail
    assert len(b) == nameoff, (len(b), nameoff)
    b += nt
    for i in imports: b += struct.pack('<iiiiiiii', i['cp'], 0, i['cn'], 0, i['outer'], i['on'], 0, 0)
    for e in exports:
        b += struct.pack('<iiii', e['cls'], e.get('sup', 0), 0, e.get('outer', 0)) + struct.pack('<ii', e['name'], 0) + struct.pack('<I', 0) + struct.pack('<qq', 0, 0) + b'\0' * 52
    assert len(b) == hdr
    return bytes(b)

def bp_pair(char, skin, kind, parent_skin='001', sfx_names=()):
    """a Blueprint package <char><skin>_<kind>BP whose class derives from <char><parent_skin>_<kind>BP_C"""
    S = char + skin; P = char + parent_skin
    pkg = '/Game/Marvel/Characters/%s/%s/%s_%sBP' % (char, S, S, kind)
    ppkg = '/Game/Marvel/Characters/%s/%s/%s_%sBP' % (char, P, P, kind)
    names = [pkg, '%s_%sBP' % (S, kind), '%s_%sBP_C' % (S, kind), 'Default__%s_%sBP_C' % (S, kind), '/Script/CoreUObject', 'Package',
             '/Script/Engine', 'BlueprintGeneratedClass', 'Blueprint', 'Class', '/Script/MarvelBase', 'MarvelBP']
    nm = {n: i for i, n in enumerate(names)}
    if skin != '001':
        names += [ppkg, '%s_%sBP_C' % (P, kind)]
        nm[ppkg] = len(names) - 2; nm['%s_%sBP_C' % (P, kind)] = len(names) - 1
    names += list(sfx_names)
    # imports (index -1.. -n): 0 script package Engine, 1 class BlueprintGeneratedClass, [2 parent pkg, 3 parent class]
    imps = [dict(cp=nm['/Script/CoreUObject'], cn=nm['Package'], outer=0, on=nm['/Script/Engine']),
            dict(cp=nm['/Script/CoreUObject'], cn=nm['Class'], outer=-1, on=nm['BlueprintGeneratedClass'])]
    if skin != '001':
        imps += [dict(cp=nm['/Script/CoreUObject'], cn=nm['Package'], outer=0, on=nm[ppkg]),
                 dict(cp=nm['/Script/Engine'], cn=nm['BlueprintGeneratedClass'], outer=-3, on=nm['%s_%sBP_C' % (P, kind)])]
        sup = -4
    else:
        imps += [dict(cp=nm['/Script/CoreUObject'], cn=nm['Class'], outer=-1, on=nm['MarvelBP'])]
        sup = -3
    exps = [dict(cls=-2, sup=0, outer=0, name=nm['%s_%sBP' % (S, kind)]),
            dict(cls=-2, sup=sup, outer=0, name=nm['%s_%sBP_C' % (S, kind)]),
            dict(cls=-2, sup=sup, outer=0, name=nm['Default__%s_%sBP_C' % (S, kind)])]
    ua = build_uasset(pkg, names, imps, exps, namesref=0, seed=int(S) % 9973 + len(kind))
    return ua, b'UEXP' + S.encode() + kind.encode() + b'\0' * 32

def snd_table(char, skin):
    S = char + skin; pkg = '/Game/Marvel/Characters/%s/%s/%s_SoundTable' % (char, S, S)
    names = [pkg, S + '_SoundTable', 'sfx_%s_hit' % S, 'sfx_%s_fire' % S]
    return build_uasset(pkg, names, [], [dict(cls=0, name=1)], seed=int(S) % 7919), b'UEXPSND' + S.encode() + b'\0' * 16

def anim_asset(char, name, tags, extra=()):
    """default-skin animation asset holding sound notifies tagged with the given skin numbers"""
    pkg = '/Game/Marvel/Characters/%s/%s001/Animations/%s' % (char, char, name)
    names = [pkg, name, '/Script/CoreUObject', 'Package', 'Class', 'AN_AkEvent', '/Script/Wwise'] + list(extra)
    imps = [dict(cp=2, cn=3, outer=0, on=6), dict(cp=2, cn=4, outer=-1, on=5)]
    exps = [dict(cls=-2, name=1)] + [dict(cls=-2, name=5, sup=0, outer=0) for _ in tags]
    # all notifies share the class import -2; give each export its own object id via name index 5 (AN_AkEvent)
    ua = build_uasset(pkg, names, imps, exps, namesref=0, seed=hash(name) % 1000)
    HDR = b'\x80\x03\x01\x80\x03\x01'
    u = b'\0' * 16
    for i, t in enumerate(tags):
        u += struct.pack('<iii', 5, 0, i + 2) + b'\0' * 8 + HDR + struct.pack('<ii', t, 0) + b'\0' * 12
    return ua, u

def make_vanilla(root, char='9999', skins=('301', '302', '303'), snd=('301', '302'), anims=True):
    def put(rel, ua, ux):
        d = os.path.join(root, 'Marvel', 'Content', 'Marvel', 'Characters', char, *rel[:-1]); os.makedirs(d, exist_ok=True)
        open(os.path.join(d, rel[-1] + '.uasset'), 'wb').write(ua); open(os.path.join(d, rel[-1] + '.uexp'), 'wb').write(ux)
    for sk in ('001',) + tuple(skins):
        for k in ('Child', 'Show', 'Like'):
            ua, ux = bp_pair(char, sk, k); put([char + sk, '%s%s_%sBP' % (char, sk, k)], ua, ux)
    for sk in snd:
        ua, ux = snd_table(char, sk); put([char + sk, '%s%s_SoundTable' % (char, sk)], ua, ux)
    if anims:
        ua, ux = anim_asset(char, 'AS_Walk', [1, 1, 301, 301, 302, 302]); put([char + '001', 'Animations', 'AS_Walk'], ua, ux)
