#!/usr/bin/env python3
"""
mrswap.py - Marvel Rivals "default skin -> other skin" mesh/SFX swap builder
(v2: the skin that gets replaced can be any skin, not only the default: --target-skin 302 ; omitted = default 001)
(reproduces the technique used by the Violet Veil mod, parameterised for any skin)

USAGE  (A) from scratch - no working mod needed:
  python3 mrswap.py --vanilla <folder with vanilla BPs of the default + ALL skins> --char 1024 --new-skin 304 --out <new mod folder> [--ids MarvelRivalsCharacterIDs.md] [--sfx-skin 302 | --sfx-skin default | --no-sfx]
         builds the BQ copies of the default, re-points every other skin, makes the new default from the new skin's BPs,
         copies a skin's <skin>_SoundTable onto the default's (by default the new skin's; choose another with --sfx-skin,
         see the choices with:  python3 mrswap.py --vanilla <folder> --char 1024 --list-sfx [--ids ...]), then checks the result.

USAGE  (B) from a working mod of the same hero:
  python3 mrswap.py --template <working mod folder> --vanilla <folder with vanilla BP files of NEW skin>
                    --char 1048 --old-skin 504 --new-skin 304 --out <new mod folder>
                    [--new-sfx-skin 304] [--old-sfx-skin 504] [--keep-template-sfx]

  --template      a WORKING swap mod (e.g. PsylockeVioletVeil_9999999_P). Everything not swapped is copied from it:
                  the ...BQ copies of the original default and the re-pointed BPs of all other skins.
  --vanilla       folder (searched recursively) containing 1048<new>_ChildBP/LikeBP/ShowBP .uasset/.uexp from the game
  --old-skin      skin the template mod used (504)      --new-skin  skin you want as the default look (304)
  --new-sfx-skin  skin-ID tag whose sounds the default should use (default: same as --new-skin)
  --old-sfx-skin  tag the template promoted to "1" (default: same as --old-skin); it is restored to this tag
  --keep-template-sfx
                  keep the template mod's sounds: the montages in 1048001/Animations are copied from the template
                  untouched, so the default skin keeps playing the template skin's audio (e.g. Violet Veil's)
                  while the model/VFX/BPs become the new skin. (--new-sfx-skin / --old-sfx-skin are ignored.)
                  --no-sfx is the old name for the same thing.
"""
import argparse, json, glob, os, re, shutil, struct, sys

# ---------------------------------------------------------------- .uasset reading
class R:
    def __init__(s, b, p=0): s.b = b; s.p = p
    def i32(s): v = struct.unpack_from('<i', s.b, s.p)[0]; s.p += 4; return v
    def u32(s): v = struct.unpack_from('<I', s.b, s.p)[0]; s.p += 4; return v
    def i64(s): v = struct.unpack_from('<q', s.b, s.p)[0]; s.p += 8; return v
    def fstr(s):
        n = s.i32()
        if n == 0: return ''
        if n < 0:
            t = s.b[s.p:s.p + (-n) * 2 - 2].decode('utf-16le'); s.p += (-n) * 2; return t
        t = s.b[s.p:s.p + n - 1].decode('latin1'); s.p += n; return t

def parse(path):
    b = open(path, 'rb').read(); r = R(b); h = {}
    for _ in range(7): r.i32()
    h['hdrsize'] = r.i32(); h['pkgname_pos'] = r.p; h['pkgname'] = r.fstr(); r.u32()
    h['name_pos'] = r.p; h['namecnt'] = r.i32(); h['nameoff'] = r.i32()
    h['soft_pos'] = r.p; r.i32(); r.i32(); r.i32(); r.i32()
    h['expcnt'] = r.i32(); h['expoff'] = r.i32(); h['impcnt'] = r.i32(); h['impoff'] = r.i32()
    h['tail'] = r.p + 20                                        # summary tail (generations, bulk offset, ..., names-referenced count)
    h['namesref'] = struct.unpack_from('<i', b, h['tail'] + 100)[0]
    r.p = h['nameoff']; names = []; hashes = []
    for _ in range(h['namecnt']):
        names.append(r.fstr()); hashes.append(b[r.p:r.p + 4]); r.p += 4
    h['names'] = names; h['hashes'] = hashes; h['name_end'] = r.p
    return b, h

def fn(h, idx): return h['names'][idx]
def fstr_bytes(s):
    try:
        e = s.encode('latin1') + b'\0'; return struct.pack('<i', len(e)) + e      # plain ASCII/Latin-1 name
    except UnicodeEncodeError:                                                      # e.g. Chinese material tags
        e = s.encode('utf-16le') + b'\0\0'; return struct.pack('<i', -(len(e) // 2)) + e

def exports(b, h):
    r = R(b, h['expoff']); out = []
    for _ in range(h['expcnt']):
        e = dict(cls=r.i32(), sup=r.i32(), tmpl=r.i32(), outer=r.i32(), name=(r.i32(), r.i32()))
        r.u32(); e['size'] = r.i64(); e['off'] = r.i64(); r.p += 52
        out.append(e)
    return out
# (export record is 96 bytes: 44 parsed above + 52 skipped)

def imports(b, h):
    r = R(b, h['impoff']); out = []
    for _ in range(h['impcnt']):
        r.i32(); r.i32(); cn = (r.i32(), r.i32()); r.i32(); on = (r.i32(), r.i32()); r.i32()
        out.append(dict(cn=cn, on=on))
    return out

_ANIM_KINDS = (('AnimationDataAssets', '/AnimationDataAssets/'), ('Animations', '/Animations/'), ('AnimBP', 'AnimBP'), ('ResTable', 'ResTable'))
def anim_refs(path):
    """'AnimationDataAssets@1016001 x7, ...': which skin folders the animation assets a Blueprint refers to live in (for the build log)"""
    c = {}
    for n in set(parse(path)[1]['names']):
        p = n.split('/')
        if p[:4] != ['', 'Game', 'Marvel', 'Characters'] or len(p) < 6: continue
        for kind, key in _ANIM_KINDS:
            if key in n: c[(kind, p[5])] = c.get((kind, p[5]), 0) + 1; break
    return ', '.join('%s@%s x%d' % (k[0], k[1], v) for k, v in sorted(c.items())) or 'none'

# ---------------------------------------------------------------- BP swap (author's technique)
def make_default_bp(src_path, srcid):
    """vanilla 1048<srcid>_<Kind>BP.uasset -> replacement for 1048001_<Kind>BP.uasset"""
    kind = re.search(r'_(Child|Like|Show)BP\.uasset$', src_path).group(1)
    b, h = parse(src_path)
    names = list(h['names']); old_cnt = len(names); old_end = h['name_end']; old_hdr = h['hdrsize']
    S = '1048' + srcid
    par = re.compile(r'^/Game/Marvel/Characters/1048/1048001/1048001_(Child|Like|Show)BP$')
    own_pkg = re.compile(r'^/Game/Marvel/Characters/1048/%s/%s_%sBP$' % (S, S, kind))
    own_cls = re.compile(r'^(Default__)?%s_%sBP_C$' % (S, kind))
    new = []
    for n in names:
        if par.match(n): n = n[:-2] + 'BQ'                      # parent -> stashed original (BQ)
        elif own_pkg.match(n): n = n.replace('/' + S + '/', '/1048001/').replace(S + '_', '1048001_')
        elif own_cls.match(n): n = n.replace(S + '_', '1048001_')
        new.append(n)
    pkg = h['pkgname'].replace('/' + S + '/', '/1048001/').replace(S + '_', '1048001_')
    seen = {}; keep = []; remap = []                            # dedupe, keep first
    for i, n in enumerate(new):
        if n in seen: remap.append(seen[n])
        else: seen[n] = len(keep); remap.append(len(keep)); keep.append(i)
    nb = b''.join(fstr_bytes(new[i]) + h['hashes'][i] for i in keep)
    delta = (old_end - h['nameoff']) - len(nb)
    hdr = bytearray(b[:h['nameoff']])
    a, c = fstr_bytes(h['pkgname']), fstr_bytes(pkg); assert len(a) == len(c)
    hdr[h['pkgname_pos']:h['pkgname_pos'] + len(c)] = c
    struct.pack_into('<i', hdr, h['name_pos'], len(keep))
    p = h['soft_pos']; npos = h['tail'] + 100                    # npos: "names referenced from export data" count; it is the only count that follows the name table
    while p + 4 <= h['nameoff']:
        v = struct.unpack_from('<i', hdr, p)[0]
        # a count that merely EQUALS the old name count (e.g. the preload dependency count) must be left alone - only the field at npos is the name count
        if p == npos and v == old_cnt: struct.pack_into('<i', hdr, p, len(keep))
        elif p != npos and old_end <= v < old_hdr: struct.pack_into('<i', hdr, p, v - delta)
        p += 4
    body = bytearray(b[old_end:old_hdr])
    for i in range(h['impcnt']):
        o = h['impoff'] - old_end + i * 32
        for fo in (0, 8, 20):
            idx, num = struct.unpack_from('<ii', body, o + fo); struct.pack_into('<ii', body, o + fo, remap[idx], num)
    for i in range(h['expcnt']):
        o = h['expoff'] - old_end + i * 96
        idx, num = struct.unpack_from('<ii', body, o + 16); struct.pack_into('<ii', body, o + 16, remap[idx], num)
    out = bytes(hdr) + nb + bytes(body) + b'\0' * delta       # pad: header size must stay identical
    assert len(out) == old_hdr
    return out

# ---------------------------------------------------------------- SFX montage retagging
KNOWN = {0, 1, 301, 302, 304, 309, 310, 313, 314, 502, 504, 505, 506, 999}
HDR = b'\x80\x03\x01\x80\x03\x01'

def class_name(h, imps, e):
    return fn(h, imps[-e['cls'] - 1]['on'][0]) if e['cls'] < 0 else '?'

def sound_records(uasset, uexp):
    b, h = parse(uasset); exps = exports(b, h); imps = imports(b, h)
    u = open(uexp, 'rb').read()
    base = os.path.basename(uasset)[:-7]
    mt = [e for e in exps if fn(h, e['name'][0]) == base][0]
    s = mt['off'] - h['hdrsize']; d = u[s:s + mt['size']]
    out = []
    for i, e in enumerate(exps):
        if not class_name(h, imps, e).startswith('AN_AkEvent'): continue
        ref = i + 1; k = -1
        for nm in ('AN_AkEvent', 'AN_AkEventBreath'):
            if nm in h['names']:
                k = d.find(struct.pack('<iii', h['names'].index(nm), 0, ref))
                if k >= 0: break
        assert k >= 0, (base, ref)
        hp = d.find(HDR, k, k + 60); assert hp >= 0
        a, bb = struct.unpack_from('<ii', d, hp + 6)
        if bb != 0 and bb in KNOWN and a < 300: pos, skin = hp + 10, bb      # layout with track index
        else: pos, skin = hp + 6, a                                          # layout without
        assert skin in KNOWN, (base, ref, a, bb)
        nm, num = e['name']; out.append(dict(obj=fn(h, nm) + ('_%d' % (num - 1) if num else ''), skin=skin, upos=s + pos))
    return u, out

def retag_montages(anim_dir, old_tag, new_tag, log):
    for f in sorted(glob.glob(os.path.join(anim_dir, '*_MT.uasset'))):
        n = os.path.basename(f)[:-7]
        u, recs = sound_records(f, f[:-7] + '.uexp'); u = bytearray(u); cnt = 0
        for r in recs:
            new = None
            if n.endswith('_End_MT') and r['skin'] == 1:
                new = 999 if r['obj'] == 'AN_AkEvent_0' else old_tag   # End montage: default's own entry also sat on skin 1
            elif r['skin'] == 1: new = old_tag                          # restore previous promoted skin
            elif r['skin'] == new_tag: new = 1                          # promote new skin's sounds to default
            if new is not None: struct.pack_into('<H', u, r['upos'], new); cnt += 1
        open(f[:-7] + '.uexp', 'wb').write(u); log('  %-22s %d sound records retagged' % (n, cnt))


# ---------------------------------------------------------------- generic rewrite (rename name-table entries, keep header size)
def rewrite_asset(src_path, name_fn, pkg_fn=None):
    """Return new .uasset bytes with every name-table entry passed through name_fn, or None if nothing changed.
    Duplicate names created by the rename are merged (first kept). Header size stays identical (zero padded),
    so the .uexp and all export offsets stay valid."""
    b, h = parse(src_path)
    old = list(h['names']); new = [name_fn(n) for n in old]
    pkg = (pkg_fn or name_fn)(h['pkgname'])
    if new == old and pkg == h['pkgname']: return None
    old_cnt = len(old); old_end = h['name_end']; old_hdr = h['hdrsize']
    # Merge names that became identical. A duplicate in the header-only part of the table (index >= namesref) is dropped.
    # A duplicate among the names used by export data keeps its slot as an unreferenced placeholder, so every index
    # used inside the .uexp stays valid; the .uasset header is re-pointed to the surviving entry.
    newset = set(new); pos = {}; final = []; remap = []; tombs = []
    for i, n in enumerate(new):
        if n not in pos:
            pos[n] = len(final); final.append((n, h['hashes'][i])); remap.append(pos[n])
        elif i >= h['namesref']:
            remap.append(pos[n])
        else:
            t = old[i]
            while t in newset or t in pos: t += '_'
            final.append((t, h['hashes'][i])); remap.append(pos[n]); tombs.append(i)
    assert all(remap[i] == i for i in range(h['namesref']) if i not in tombs), 'export-data names moved: %s' % src_path
    if tombs:                                                   # placeholders: is the old index also present as a plain number in the export data?
        u = open(os.path.splitext(src_path)[0] + '.uexp', 'rb').read(); hits = 0
        for e in exports(b, h):
            d = u[e['off'] - old_hdr:e['off'] - old_hdr + e['size']]
            vals = [struct.unpack_from('<i', d, o)[0] for o in range(len(d) - 3)]
            hits += sum(vals.count(t) for t in tombs)
        if hits: print('     note: %s - %d number(s) in the export data equal a merged name index; these are normally object references, not names' % (os.path.basename(src_path), hits))
    keep = final
    nb = b''.join(fstr_bytes(t) + hs for t, hs in keep)
    delta = (old_end - h['nameoff']) - len(nb); assert delta >= 0
    hdr = bytearray(b[:h['nameoff']])
    a, c = fstr_bytes(h['pkgname']), fstr_bytes(pkg); assert len(a) == len(c), 'package name length changed'
    hdr[h['pkgname_pos']:h['pkgname_pos'] + len(c)] = c
    struct.pack_into('<i', hdr, h['name_pos'], len(keep))
    p = h['soft_pos']; npos = h['tail'] + 100                    # only the field at npos is the (names referenced) count; other counts that equal the old name count stay
    while p + 4 <= h['nameoff']:
        v = struct.unpack_from('<i', hdr, p)[0]
        if p == npos and v == old_cnt: struct.pack_into('<i', hdr, p, len(keep))
        elif p != npos and old_end <= v < old_hdr: struct.pack_into('<i', hdr, p, v - delta)
        p += 4
    body = bytearray(b[old_end:old_hdr])
    for i in range(h['impcnt']):
        o = h['impoff'] - old_end + i * 32
        for fo in (0, 8, 20):
            idx, num = struct.unpack_from('<ii', body, o + fo); struct.pack_into('<ii', body, o + fo, remap[idx], num)
    for i in range(h['expcnt']):
        o = h['expoff'] - old_end + i * 96
        idx, num = struct.unpack_from('<ii', body, o + 16); struct.pack_into('<ii', body, o + 16, remap[idx], num)
    out = bytes(hdr) + nb + bytes(body) + b'\0' * delta
    assert len(out) == old_hdr
    return out

# ---------------------------------------------------------------- sounds that live in ANIMATION files (Psylocke etc.)
# Every sound notify (AN_AkEvent*, breath, footsteps) inside the default skin's animation assets carries a skin tag:
# 1 = the default skin, 3 digits (e.g. 304) = that skin. The game plays the notifies whose tag matches the equipped skin.
# To make the default play skin X's sounds: park the default's notifies (1 -> 999) and promote X's (X -> 1).
def valid_skin(v): return v in (0, 1, 999) or 100 <= v <= 899
def tag_ok(v): return valid_skin(v) or 2 <= v <= 99                # a tag that follows a track index: also the 00x skins' own numbers (002 has sounds of its own)

def locate_tag(d, k, span=90):
    """(position, skin) of the skin-tag field of the notify record whose name FName sits at d[k]"""
    hp = d.find(HDR, k, k + span)
    if hp < 0: return None
    a, b = struct.unpack_from('<ii', d, hp + 6)
    if valid_skin(a) and not (a == 1 and b != 0 and tag_ok(b)): return hp + 6, a      # layout without track index
    if 2 <= a < 100 or (a == 1 and tag_ok(b)):
        if tag_ok(b): return hp + 10, b                                                # layout with track index
    return None

def anim_records(uasset):
    """-> (uexp bytes, [dict(cls, tag, upos)]) for every AN_Ak* sound notify; the whole .uexp is searched because some
    assets have a main object whose name differs from the file name"""
    b, h = parse(uasset); u = open(uasset[:-7] + '.uexp', 'rb').read(); out = []
    akn = [n for n in h['names'] if n.startswith('AN_Ak')]
    if not akn: return u, out
    exps = exports(b, h); imps = imports(b, h)
    for i, e in enumerate(exps):
        c = class_name(h, imps, e)
        if not c.startswith('AN_Ak'): continue
        k = -1
        for nm in akn:
            k = u.find(struct.pack('<iii', h['names'].index(nm), 0, i + 1))
            if k >= 0: break
        loc = locate_tag(u, k) if k >= 0 else None
        out.append(dict(cls=c, tag=loc[1] if loc else None, upos=loc[0] if loc else None))
    return u, out

def find_sound_assets(vanilla, char, skin='001'):
    """assets of a skin (default: the default skin) that can hold skin-tagged sounds: everything under <char><skin>/Animations and <char><skin>/Weapons"""
    rx = re.compile(r'(?:^|/)%s/%s%s/(?:Animations|Weapons)(?:/|$)' % (char, char, skin)); res = []
    for dp, _, fs in os.walk(vanilla):
        if not rx.search(dp.replace('\\', '/') + '/'): continue
        for f in sorted(fs):
            p = os.path.join(dp, f)
            if f.endswith('.uasset') and os.path.isfile(p[:-7] + '.uexp'): res.append(p)
    return res

_SOUND_CACHE = {}
def sound_info(vanilla, char):
    """{'assets': n animation files found, 'tags': {skin tag: number of sound entries}}  (cached; ~2 s per hero)"""
    key = (os.path.abspath(vanilla), char)
    if key not in _SOUND_CACHE:
        files = find_sound_assets(vanilla, char); tags = {}
        for f in files:
            try:
                if not any(n.startswith('AN_Ak') for n in parse(f)[1]['names']): continue
                for r in anim_records(f)[1]:
                    if r['tag'] is not None and (2 <= r['tag'] <= 899): tags[r['tag']] = tags.get(r['tag'], 0) + 1
            except Exception: continue
        tabs = set(); trx = re.compile(r'^%s(\d{3})_SoundTable\.uasset$' % re.escape(char))
        for dp, _, fs in os.walk(vanilla):
            for f in fs:
                m = trx.match(f)
                if m: tabs.add(m.group(1))
        _SOUND_CACHE[key] = dict(assets=len(files), tags=tags, tables=tabs)
    return _SOUND_CACHE[key]

def anim_tag(info, n):
    """the tag the sounds of skin n carry inside the animations: n itself, or - for a 00x skin that has its own SoundTable, whose animation sounds
    are filed under the same costume's 5xx number (skin 002 = Lady Loki = tag 502: her melee voice is only there) - n + 500. None when there are none.
    A 00x skin without a SoundTable of its own (a recolor like Loki 004) never borrows the 5xx skin's sounds: that is a different costume.
    info = sound_info(...)"""
    tags = info['tags']
    if tags.get(n): return n
    if 0 < n < 100 and ('%03d' % n) in info['tables'] and tags.get(n + 500): return n + 500
    return None

def sound_skins(vanilla, char, tabs):
    """3-digit skin numbers whose sounds can be used: a SoundTable and/or tagged sounds in the default's animations"""
    return sorted({s for (c, s) in tabs if c == char and s != '001'} | {'%03d' % t for t in sound_info(vanilla, char)['tags']} | set(gas_info(vanilla, char)['skins']))

# ---------------------------------------------------------------- Punisher (1014): team-up audio lives in <skin>_GAS_SoundTable
# Punisher's team-up primary-fire sounds are not in the normal SoundTable and not in the animations. They are two rows of
# <char><skin>_GAS_SoundTable (a MarvelGAS-plugin DataTable that sits in the default skin's folder):
#     10147005 -> sfx_<skin>_101470_c_sp2_left_ar_shoot_play    (rifle)
#     10147006 -> sfx_<skin>_101470_c_sp2_left_sg_shoot_play    (shotgun)
# All other rows point at shared sfx_1014001_* ability events and are identical for every skin. Only skins 300/501/502
# have events of their own. The swap keeps the vanilla default table and re-points just those two rows.
GAS_ROWS = {'1014': ('10147005', '10147006')}
GAS_ROOT = ('Marvel', 'Plugins', 'MarvelGAS', 'Content', 'Marvel', 'Characters')
_GAS_CACHE = {}

def gas_rows(uasset):
    """{row name: (AkAudioEvent name, its package path)} for a *_GAS_SoundTable (each row holds exactly one event reference)"""
    import bisect
    b, h = parse(uasset); u = open(uasset[:-7] + '.uexp', 'rb').read(); im = imports_full(b, h)
    rowidx = [i for i, n in enumerate(h['names']) if n.isdigit()]
    keys = []
    for i in rowidx:                                             # row key = FName(idx, 0) followed by the table's property header
        pat = struct.pack('<ii', i, 0) + b'\x80\x1f\x40'; k = u.find(pat)
        while k >= 0: keys.append((k, i)); k = u.find(pat, k + 1)
    keys.sort(); starts = [k for k, _ in keys]; out = {}
    for o in range(len(u) - 8):
        v = struct.unpack_from('<i', u, o)[0]
        if not (-len(im) <= v <= -1 and u[o + 4:o + 7] == b'\x01\x01\x01'): continue
        ev = nm(h, im[-v - 1]['on'])
        if not ev.startswith('sfx_'): continue
        j = bisect.bisect_left(starts, o) - 1
        if j < 0: continue
        pk = nm(h, im[-im[-v - 1]['outer'] - 1]['on']) if im[-v - 1]['outer'] < 0 else ''
        out[h['names'][keys[j][1]]] = (ev, pk)
    if len(out) != len(rowidx): raise ValueError('could not read all %d rows of %s (found %d)' % (len(rowidx), os.path.basename(uasset), len(out)))
    return out

def gas_info(vanilla, char):
    """{'default': path of <char>001_GAS_SoundTable or None, 'skins': {skin: {'path', 'rows'}}}; 'skins' only lists skins whose
    table has primary-fire team-up events of its own (Punisher 300 / 501 / 502). Empty for heroes other than Punisher."""
    key = (os.path.abspath(vanilla), char)
    if key in _GAS_CACHE: return _GAS_CACHE[key]
    res = dict(default=None, skins={})
    if char in GAS_ROWS:
        for dp, _, fs in os.walk(vanilla):
            for f in sorted(fs):
                mt = re.match(r'^%s(\d{3})_GAS_SoundTable\.uasset$' % char, f); p = os.path.join(dp, f)
                if not mt or not os.path.isfile(p[:-7] + '.uexp'): continue
                sk = mt.group(1)
                if sk == '001': res['default'] = res['default'] or p; continue
                if sk in res['skins']: continue
                try: rows = gas_rows(p)
                except Exception: continue
                if all(r in rows and rows[r][0].startswith('sfx_%s%s_' % (char, sk)) for r in GAS_ROWS[char]): res['skins'][sk] = dict(path=p, rows=rows)
    _GAS_CACHE[key] = res
    return res

def swap_gas_table(a, char, sfx, log):
    """write <char>001_GAS_SoundTable = the vanilla default table with its primary-fire team-up rows re-pointed to skin `sfx`'s
    events. Falls back to renaming the skin's own table when the vanilla default table is not in the folder. -> True if written"""
    info = gas_info(a.vanilla, char); sk = info['skins'].get(sfx)
    if not sk: return False
    tgt = getattr(a, 'target', None) or '001'
    if tgt == sfx: return False
    D = char + tgt                                               # identity of the skin being replaced (<char>001 = the default)
    if tgt == '001': base = info['default'] or sk['path']
    elif tgt in info['skins']: base = info['skins'][tgt]['path']  # another skin: its own table, only the two team-up rows change
    else:
        log('SFX teamup primary fire: skin %s has no GAS_SoundTable of its own - not swapped' % tgt); return False
    brows = gas_rows(base); ren = {}
    for r in GAS_ROWS[char]:
        (old, oldpk), (new, newpk) = brows[r], sk['rows'][r]
        if any(v[0] == old for rr, v in brows.items() if rr not in GAS_ROWS[char]):
            raise ValueError('event %s is also used by another row - refusing to rename it' % old)
        if old != new: ren[old] = new; ren[oldpk] = newpk
    def f(n):
        if n in ren: return ren[n]
        if n.endswith('_GAS_SoundTable'): return re.sub(r'(?<![0-9])%s\d{3}(?=_GAS_SoundTable$)' % char, D, n)
        return n
    data = rewrite_asset(base, f)
    if data is None: data = open(base, 'rb').read()
    d = os.path.join(a.out, *GAS_ROOT, char, char + '001'); os.makedirs(d, exist_ok=True)   # all of a hero's GAS tables sit in the default skin's folder
    dest = os.path.join(d, D + '_GAS_SoundTable.uasset')
    open(dest, 'wb').write(data); shutil.copyfile(base[:-7] + '.uexp', dest[:-7] + '.uexp')
    got = gas_rows(dest)                                          # read it back: only the primary-fire rows may differ from the base
    for r, v in brows.items():
        want = sk['rows'][r][0] if r in GAS_ROWS[char] else v[0]
        if got.get(r, ('',))[0] != want: raise RuntimeError('GAS table check failed for row %s: %s instead of %s' % (r, got.get(r), want))
    log('SFX teamup primary fire: %s_GAS_SoundTable rows %s now play skin %s\'s events' % (D, ' / '.join(GAS_ROWS[char]), sfx))
    for r in GAS_ROWS[char]: log('     %s -> %s' % (r, got[r][0]))
    if tgt == '001' and not info['default']:
        log('     note: no %s001_GAS_SoundTable in your folder - built from skin %s\'s own table (the other rows are identical in the vanilla files checked). Extract the vanilla default table for an exact copy.' % (char, sfx))
    return True

def retag_asset(uasset, sfx_tag, tgt_tag=1, alias=None, voice=None):
    """-> (new .uexp bytes, parked, promoted, notes, unreadable, promoted by the voice)
    tgt_tag = tag of the skin that gets replaced: 1 for the default skin, the 3-digit skin number for any other skin
    voice = the costume whose voice the chosen skin speaks with (Seaside Siren 504 speaks with Lady Loki's 502): her breathing notifies carry that costume's tag, so where the chosen skin has none of its own they are used"""
    u, recs = anim_records(uasset); u = bytearray(u); parked = promoted = 0; notes = []; by_voice = 0
    for cls in sorted({r['cls'] for r in recs}):
        grp = [r for r in recs if r['cls'] == cls and r['tag'] is not None]
        D = [r for r in grp if r['tag'] == tgt_tag]; T = [r for r in grp if r['tag'] == sfx_tag]; used = sfx_tag
        if not T and alias: T = [r for r in grp if r['tag'] == alias]; used = alias      # a 00x skin with a SoundTable of its own: its animation sounds are tagged 5xx
        via = False
        if not T and voice and cls.startswith('AN_AkEventBreath'): T = [r for r in grp if r['tag'] == voice]; used = voice; via = bool(T)   # breathing is part of the voice
        if not T: continue
        if len(D) > len(T): notes.append('%s: default has %d entries but skin %d only %d - left unchanged' % (cls, len(D), used, len(T))); continue
        for r in D: struct.pack_into('<H', u, r['upos'], 999); parked += 1
        for r in T: struct.pack_into('<H', u, r['upos'], tgt_tag); promoted += 1
        if via: by_voice += len(T)
    return bytes(u), parked, promoted, notes, sum(1 for r in recs if r['tag'] is None), by_voice

def voice_tag(a, tag, use, tgt_tag):
    """the costume number whose voice the chosen skin speaks with (from the game's skin table), when it is another one than the skin itself / its animation tag / the replaced skin; else None"""
    v = getattr(a, 'voice_skin', None)
    try: v = int(v) if v else None
    except ValueError: return None
    return v if v and v not in (tag, use, tgt_tag) and 100 <= v <= 899 else None

def sound_folders(a, tag, use, tgt_tag):
    """skin folders besides the default's whose animations the swapped default may play: the chosen skin's, its animation tag's, and the costume whose voice it speaks with (Lady Loki = 502, her Blueprint folder 002)"""
    v = voice_tag(a, tag, use, tgt_tag); F = ['%03d' % tag, '%03d' % use]
    if v: F += ['%03d' % v] + (['%03d' % (v - 500)] if 502 <= v <= 599 else [])
    return list(dict.fromkeys(F))

def swap_animation_sounds(a, char, sfx, log):
    """write every default animation asset that holds skin-`sfx` sounds into the mod with the tags swapped. -> number written"""
    tag = int(sfx); written = parked_t = prom_t = voice_t = 0; byfolder = {}; issues = []
    tgt = getattr(a, 'target', None) or '001'; tgt_tag = 1 if tgt == '001' else int(tgt)
    D = char + '001'
    use = anim_tag(sound_info(a.vanilla, char), tag); voice = voice_tag(a, tag, use, tgt_tag)
    if use and use != tag: log('SFX skin %03d keeps its sounds inside the animations under its other number %d - those are used' % (tag, use))
    for f in find_sound_assets(a.vanilla, char):
        if not any(n.startswith('AN_Ak') for n in parse(f)[1]['names']): continue
        data, pk, pr, notes, unres, bv = retag_asset(f, tag, tgt_tag, use if use != tag else None, voice)
        if unres:
            ev = [n for n in parse(f)[1]['names'] if re.match(r'(?i)(vo|sfx|play|stop)_', n)]
            issues.append('%s: %d sound entries with an unreadable tag (no skin tag = they play for every skin)%s' % (os.path.basename(f), unres, (' events: ' + ', '.join(ev[:6])) if ev else ''))
        issues += ['%s: %s' % (os.path.basename(f)[:-7], x) for x in notes]
        if not pr: continue
        norm = f.replace('\\', '/'); i = norm.rfind('/%s/%s/' % (char, D))
        rel = norm[i + 1:].split('/')
        dest = os.path.join(a.out, 'Marvel', 'Content', 'Marvel', 'Characters', *rel)
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        shutil.copyfile(f, dest); open(dest[:-7] + '.uexp', 'wb').write(data)
        written += 1; parked_t += pk; prom_t += pr; voice_t += bv; key = '/'.join(rel[2:-1]) or '(top)'; byfolder[key] = byfolder.get(key, 0) + 1
    log('SFX animations: %d file(s) changed %s' % (written, dict(sorted(byfolder.items()))))
    log('SFX %s sound entries parked: %d | skin %s entries made %s\'s: %d' % ('default' if tgt == '001' else 'skin ' + tgt, parked_t, sfx, 'the default' if tgt == '001' else 'skin ' + tgt, prom_t))
    if voice and voice_t: log('SFX breathing: skin %s has none of its own - %d breathing entr%s of skin %d (the voice it speaks with) %s used' % (sfx, voice_t, 'y' if voice_t == 1 else 'ies', voice, 'is' if voice_t == 1 else 'are'))
    for x in issues[:10]: log('     note: ' + x)
    return written

def tag_counts(files):
    """({tag: sound entries} over the readable tags, number of entries without a readable tag, files that hold sounds)"""
    tags = {}; unres = 0; held = 0
    for f in files:
        try:
            if not any(n.startswith('AN_Ak') for n in parse(f)[1]['names']): continue
            recs = anim_records(f)[1]
        except Exception: continue
        held += 1
        for r in recs:
            if r['tag'] is None: unres += 1
            else: tags[r['tag']] = tags.get(r['tag'], 0) + 1
    return tags, unres, held

def breath_report(vanilla, char, folders, log):
    """what the log needs to show where a hero's breathing comes from: per skin folder, the sound events with 'breath' in their name that its animation assets refer to (a male and a female one in the same file = both are played unless their tags tell them apart)"""
    for F in folders:
        hits = []
        for f in find_sound_assets(vanilla, char, F):
            try: nm = sorted(n for n in parse(f)[1]['names'] if re.search('(?i)breath', n) and not n.startswith('/') and not n.startswith('AN_'))
            except Exception: continue
            if nm: hits.append('%s: %s' % (os.path.basename(f)[:-7], ', '.join(nm[:4])))
        if hits: log('SFX breath events in the animations of skin %s%s: %s%s' % (char, F, '; '.join(hits[:6]), '; +%d more file(s)' % (len(hits) - 6) if len(hits) > 6 else ''))

def swap_costume_sounds(a, char, sfx, log):
    """The skin whose sounds are used can have animations of its own (Lady Loki's costume, 1016502: her melee, walk... - the animation data files of the swap make the default play them). Their sound notifies
    carry skin tags just like the default's: the default's own (male) ones are tagged 1, the costume's 5xx / 00x. So they get the same treatment as the default's animations: tag 1 parked, the costume's made 1.
    Written under the costume's own folder. -> number of files written"""
    tag = int(sfx); tgt = getattr(a, 'target', None) or '001'; tgt_tag = 1 if tgt == '001' else int(tgt)
    use = anim_tag(sound_info(a.vanilla, char), tag) or tag
    written = 0; folders = sound_folders(a, tag, use, tgt_tag)
    breath_report(a.vanilla, char, ['001'] + folders, log)
    for F in folders:
        if F == tgt: continue
        files = find_sound_assets(a.vanilla, char, F)
        if not files: continue
        tags, unres, held = tag_counts(files)
        if not held: continue
        log('SFX skin %s%s has animations of its own: %d file(s) with sounds, entries by tag %s%s' % (char, F, held, pyrepr_tags(tags), ', %d without a readable tag' % unres if unres else ''))
        n = parked_t = prom_t = 0; byfolder = {}; issues = []
        for f in files:
            if not any(x.startswith('AN_Ak') for x in parse(f)[1]['names']): continue
            data, pk, pr, notes, unres_f, _bv = retag_asset(f, tag, tgt_tag, use if use != tag else None, voice_tag(a, tag, use, tgt_tag))
            issues += ['%s: %s' % (os.path.basename(f)[:-7], x) for x in notes]
            if not pr: continue
            norm = f.replace('\\', '/'); i = norm.rfind('/%s/%s%s/' % (char, char, F)); rel = norm[i + 1:].split('/')
            dest = os.path.join(a.out, 'Marvel', 'Content', 'Marvel', 'Characters', *rel)
            os.makedirs(os.path.dirname(dest), exist_ok=True)
            shutil.copyfile(f, dest); open(dest[:-7] + '.uexp', 'wb').write(data)
            n += 1; parked_t += pk; prom_t += pr; key = '/'.join(rel[2:-1]) or '(top)'; byfolder[key] = byfolder.get(key, 0) + 1
        log('SFX skin %s%s animations: %d file(s) changed %s | entries parked: %d, made %s: %d' % (char, F, n, dict(sorted(byfolder.items())), parked_t, 'the default\'s' if tgt == '001' else 'skin %s\'s' % tgt, prom_t))
        for x in issues[:10]: log('     note: ' + x)
        written += n
    return written

def breath_digit(n, char):
    """the voice number of a breath event name: 'vo_10161_breath_v_play' of hero 1016 -> '1' (0 = the default skin's own voice); None for any other name"""
    if n.startswith('/'): return None
    for d in '0123456789':
        if ('vo_%s%s_breath' % (char, d)) in n: return d
    return None

def swap_breath(a, char, sfx, log):
    """The breathing of a hero's melee / jump / landing is an AN_AkEventBreath that names its sound event directly (vo_<hero>0_breath_v_play = the default's voice; a second voice, e.g. Lady Loki's, is vo_<hero>1_...).
    The skin tags only choose between notifies; a notify that names the default's event and has no second one next to it stays the default's voice, whoever speaks. So in the animations the swapped default plays
    (its own and the costume's) the default's breath event names become the chosen skin's - only where that name is really used by this hero's files. -> number of files written"""
    tgt = getattr(a, 'target', None) or '001'
    if tgt != '001': return 0
    tag = int(sfx); use = anim_tag(sound_info(a.vanilla, char), tag) or tag
    folders = ['001'] + sound_folders(a, tag, use, 1); files = {}; names_of = {}; digits = {}; known = set()
    for F in folders:
        files[F] = find_sound_assets(a.vanilla, char, F)
        for f in files[F]:
            try: ns = list(parse(f)[1]['names'])
            except Exception: continue
            names_of[f] = ns; known.update(ns)
            for n in ns:
                d = breath_digit(n, char)
                if d is not None: digits.setdefault(F, set()).add(d)
    if not any('0' in v for v in digits.values()): return 0
    own = {d for F in folders[1:] for d in digits.get(F, ()) if d != '0'}; dflt = {d for d in digits.get('001', ()) if d != '0'}; fd = None
    if len(own) > 1: log('SFX breath: the animations of skin %s use several voices (%s) - not changed' % (sfx, ', '.join(sorted(own)))); return 0
    if len(own) == 1: fd = next(iter(own))
    elif len(dflt) == 1:
        for f in files['001']:                                                       # the default's animations hold breath notifies of the chosen skin itself: it has a voice of its own
            if f in names_of and any(n.startswith('AN_AkEventBreath') for n in names_of[f]) and any(r['cls'].startswith('AN_AkEventBreath') and r['tag'] in (tag, use) for r in anim_records(f)[1]): fd = next(iter(dflt)); break
    if fd is None: return 0
    old_tok = 'vo_%s0_breath' % char; new_tok = 'vo_%s%s_breath' % (char, fd)
    written = 0; byfolder = {}; issues = []
    for F in folders:
        for f in files[F]:
            ns = names_of.get(f)
            if not ns or not any(old_tok in n for n in ns) or not any(n.startswith('AN_AkEventBreath') for n in ns): continue
            base_ = os.path.basename(f)[:-7]; norm = f.replace('\\', '/'); i = norm.rfind('/%s/%s%s/' % (char, char, F)); rel = norm[i + 1:].split('/')
            dest = os.path.join(a.out, 'Marvel', 'Content', 'Marvel', 'Characters', *rel)
            if os.path.exists(dest): continue                                         # the sound swap wrote this one already (its second voice is promoted)
            others = {r['tag'] for r in anim_records(f)[1]} - {None, 1, 999, 500}
            if others: issues.append('%s: also holds sounds of skin(s) %s - left unchanged' % (base_, ', '.join(str(x) for x in sorted(others)))); continue
            want = {n: n.replace(old_tok, new_tok) for n in ns if old_tok in n}
            miss = [v for v in want.values() if v not in known]
            if miss: issues.append('%s: %s is not used by any of the hero\'s animation files - left unchanged' % (base_, miss[0])); continue
            data = rewrite_asset(f, lambda n: want.get(n, n))
            if data is None: continue
            os.makedirs(os.path.dirname(dest), exist_ok=True)
            open(dest, 'wb').write(data); shutil.copyfile(f[:-7] + '.uexp', dest[:-7] + '.uexp')
            written += 1; key = '/'.join(rel[1:-1]) or '(top)'; byfolder[key] = byfolder.get(key, 0) + 1
    log('SFX breath: the default\'s breath events (vo_%s0_...) are now the voice of skin %s (vo_%s%s_...) in %d animation file(s) %s' % (char, sfx, char, fd, written, dict(sorted(byfolder.items()))))
    for x in issues[:10]: log('     note: ' + x)
    return written

def pyrepr_tags(tags): return '{' + ', '.join('%d: %d' % kv for kv in sorted(tags.items())) + '}'

# ---------------------------------------------------------------- from-scratch mode (no template mod needed)
KINDS = ('Child', 'Show', 'Like')
BPNAME = re.compile(r'^(\d{4})(\d{3})_((?:[A-Z][A-Za-z]+_){0,2}(?:\d{5}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?)\.uasset$')   # also summoned actors: 1016001_PhantomSummoned_ChildBP, 1016001_Phantom_Phoenix_ChildBP   # optional 5-digit form id: Hulk 1011001_10111_ChildBP
BP_STEM = r'(?:[A-Z][A-Za-z]+_){0,2}(?:\d{5}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?'     # ChildBP / ShowBP / LikeBP / ChildActor_BP / ChildBP_Vanguard
def bp_kind(stem):
    """'ChildBP' -> 'Child'; 'ChildBP_Vanguard' -> 'Child_Vanguard'; '10111_ChildBP' (second form of a transforming hero) -> 'Child_10111'"""
    m = re.match(r'^((?:[A-Z][A-Za-z]+_){0,2})(?:(\d{5})_)?(Child|Show|Like)(?:BP|Actor_BP)(?:_([A-Z][a-z]+))?$', stem)
    return m.group(3) + ('_' + m.group(1).rstrip('_') if m.group(1) else '') + ('_' + m.group(2) if m.group(2) else '') + ('_' + m.group(4) if m.group(4) else '')
def stem_of(path): return re.sub(r'^\d{7}_', '', os.path.basename(path))[:-len('.uasset')]
def to_bq_name(n): return re.sub(r'BP(?=(?:_[A-Z][a-z]+)?$)', 'BQ', n, count=1)

def scan_vanilla(root):
    """-> ({(char, skin, kind): path}, {(char, skin): soundtable path})"""
    bps, tabs = {}, {}
    for dp, _, fs in os.walk(root):
        for f in sorted(fs, key=lambda f: ('Actor_BP' in f, f)):          # a plain _ChildBP wins over _ChildActor_BP
            m = BPNAME.match(f)
            if m and os.path.exists(os.path.join(dp, f[:-7] + '.uexp')): bps.setdefault((m.group(1), m.group(2), bp_kind(m.group(3))), os.path.join(dp, f))
            m = re.match(r'^(\d{4})(\d{3})_SoundTable\.uasset$', f)
            if m: tabs.setdefault((m.group(1), m.group(2)), os.path.join(dp, f))
    return bps, tabs

def read_ids(path, char):
    """skin ids listed for a hero. Accepts MarvelRivalsCharacterIDs.md (| table) or hero_id.txt (tab separated)"""
    skins, cur = [], None
    for line in open(path, encoding='utf-8'):
        line = line.rstrip('\r\n')
        if '|' in line: cells = [c.strip() for c in line.strip().strip('|').split('|')]; skin_col = 2
        else:
            cells = [c.strip() for c in line.split('\t')]
            skin_col = 2 if len(cells) >= 3 and re.fullmatch(r'\d{4}', cells[0]) else 0     # hero row vs continuation row
        if len(cells) <= skin_col or not re.fullmatch(r'\d{7}', cells[skin_col]): continue
        if re.fullmatch(r'\d{4}', cells[0]): cur = cells[0]
        if cur == char: skins.append(cells[skin_col])
    return skins

def read_names(path):
    """{skin id: skin name} from MarvelRivalsCharacterIDs.md or hero_id.txt (for friendlier messages)"""
    names = {}
    for line in open(path, encoding='utf-8'):
        line = line.rstrip('\r\n')
        if '|' in line: cells = [c.strip() for c in line.strip().strip('|').split('|')]; col = 2
        else:
            cells = [c.strip() for c in line.split('\t')]
            col = 2 if len(cells) >= 3 and re.fullmatch(r'\d{4}', cells[0]) else 0
        if len(cells) > col + 1 and re.fullmatch(r'\d{7}', cells[col]): names[cells[col]] = cells[col + 1]
    return names

def list_sfx(a, log=print):
    bps, tabs = scan_vanilla(a.vanilla); nm_ = read_names(a.ids) if a.ids else {}
    info = sound_info(a.vanilla, a.char)
    have = sound_skins(a.vanilla, a.char, tabs)
    log('hero %s: skins whose sounds can be used (%d animation file(s) of the default skin found):' % (a.char, info['assets']))
    for s in have:
        t = tabs.get((a.char, s)); own = 0
        if t: own = len({n for n in parse(t)[1]['names'] if re.match(r'^sfx_%s%s_' % (a.char, s), n)})
        log('   %s  %-28s SoundTable: %-3s  sound entries in animations: %-3d teamup GAS table: %s' % (s, nm_.get(a.char + s, ''), ('%d ev' % own) if t else 'no', info['tags'].get(anim_tag(info, int(s)) or 0, 0), 'yes' if s in gas_info(a.vanilla, a.char)['skins'] else 'no'))
    if not have:
        log('   none found. Sounds live in <skin>_SoundTable files and/or in the default skin\'s Animations + Weapons folders')
        log('   (extract %s001/Animations and %s001/Weapons too, not only the Blueprints).' % (a.char, a.char))

def read_heroes(path):
    """{hero id: hero name} from MarvelRivalsCharacterIDs.md or hero_id.txt"""
    heroes = {}
    for line in open(path, encoding='utf-8'):
        line = line.rstrip('\r\n')
        cells = [c.strip() for c in (line.strip().strip('|').split('|') if '|' in line else line.split('\t'))]
        if len(cells) >= 3 and re.fullmatch(r'\d{4}', cells[0]) and re.fullmatch(r'\d{7}', cells[2]): heroes[cells[0]] = cells[1]
    return heroes

def analyze_folder(vanilla, ids=None):
    """Look at an extraction folder and describe, per hero: skins with a complete Blueprint set, partial sets,
    sound tables, and (when an ID list is given) skins that are listed but missing / found but not listed."""
    bps, tabs = scan_vanilla(vanilla)
    hero_names = read_heroes(ids) if ids else {}
    skin_names = read_names(ids) if ids else {}
    res = {'vanilla': vanilla, 'hero_names': hero_names, 'skin_names': skin_names, 'heroes': {}, 'bp_files': len(bps), 'tables': len(tabs)}
    for c in sorted({k[0] for k in bps}):
        kinds = {}
        for (cc, s, k) in bps:
            if cc == c: kinds.setdefault(s, set()).add(k)
        full = sorted(s for s, v in kinds.items() if set(KINDS) <= v)
        partial = {s: sorted(set(KINDS) - v) for s, v in sorted(kinds.items()) if not set(KINDS) <= v}
        listed = [x[4:] for x in read_ids(ids, c)] if ids else []
        res['heroes'][c] = dict(char=c, name=hero_names.get(c, ''), full=full, partial=partial,
                                stems={s: {k: stem_of(p) for (cc, ss, k), p in bps.items() if cc == c and ss == s} for s in kinds}, tables=sorted(s for (cc, s) in tabs if cc == c), default_ok='001' in full, listed=listed,
                                missing=[s for s in listed if s not in full],
                                unlisted=[s for s in full if s != '001' and listed and s not in listed])
    return res

def preflight(info, char, new_skin, sfx, target='001', follow=False):
    """problems to show before building. info = analyze_folder(...) ; sfx = 'same' | 'default' | '<skin>' ; target = skin that gets replaced ('001' = default).
    -> [(level, text)] level: error|warn|info"""
    out = []; h = info['heroes'].get(char); target = target or '001'; is_default = target == '001'
    if not h: return [('error', 'No Blueprints for hero %s were found in the folder.' % char)]
    if is_default and not h['default_ok']:
        out.append(('error', 'The default skin (%s001) needs all three Blueprints (ChildBP, ShowBP, LikeBP). Missing: %s.' % (char, ', '.join(h['partial'].get('001', list(KINDS))))))
    if not is_default:
        if target not in h['full']:
            out.append(('error', 'The skin to replace (%s%s) does not have all three Blueprints in the folder (missing: %s).' % (char, target, ', '.join(h['partial'].get(target, list(KINDS))))))
        if new_skin and new_skin == target:
            out.append(('error', 'The new skin and the skin to replace are the same.'))
    if new_skin and is_default and h['default_ok'] and new_skin in h['full']:
        for k in KINDS:
            a_, b_ = h['stems']['001'].get(k), h['stems'][new_skin].get(k)
            if a_ and b_ and len(a_) != len(b_):
                out.append(('error', 'The default skin\'s %s Blueprint is named %s001_%s but skin %s\'s is %s%s_%s. Names of different length cannot be swapped yet (the file header would have to grow). Pick a skin that uses the same name, or send me the hero\'s file list.' % (k, char, a_, new_skin, char, new_skin, b_)))
    if new_skin:
        if new_skin not in h['full']:
            out.append(('error', 'Skin %s%s does not have all three Blueprints in the folder (missing: %s).' % (char, new_skin, ', '.join(h['partial'].get(new_skin, list(KINDS))))))
        ss = sound_skins(info['vanilla'], char, {(char, t): 1 for t in h['tables']}); sinf = sound_info(info['vanilla'], char)
        if sfx not in ('same', 'default') and sfx not in ss:
            out.append(('error', 'Skin %s has no sounds in your folder (no %s%s_SoundTable and no tagged sounds in the default skin\'s animations).' % (sfx, char, sfx)))
        if sfx == target:
            out.append(('error', 'Sounds cannot come from the skin that is being replaced.'))
        if sfx == 'same' and new_skin not in ss:
            out.append(('info', 'Skin %s has no sounds of its own, so %s keeps its sounds. Pick another skin under "Sound effects from" (e.g. its base skin) to change them.' % (new_skin, 'the default skin' if is_default else 'skin ' + target)))
        if sfx != 'default' and sinf['assets'] == 0:
            out.append(('warn', 'No %s001/Animations or %s001/Weapons files in the folder. Many sounds (primary fire, footsteps, abilities - all of Psylocke\'s) live there and cannot be swapped without them.' % (char, char)))
    if new_skin and char in GAS_ROWS and sfx != 'default':
        gi = gas_info(info['vanilla'], char); tgt = new_skin if sfx == 'same' else sfx
        if tgt in gi['skins'] and (is_default or target in gi['skins']):
            out.append(('info', 'Team-up primary-fire sounds will come from skin %s (%s%s_GAS_SoundTable).' % (tgt, char, tgt)))
            if is_default and not gi['default']: out.append(('info', 'No %s001_GAS_SoundTable in the folder - it will be built from the skin\'s own table. Extract the vanilla one too for an exact copy.' % char))
    others = [s for s in h['full'] if s != '001']
    if is_default and follow: out.append(('info', 'The %d other skin(s) will take the new look too (they inherit the swapped default).' % len(others)))
    elif is_default: out.append(('info', '%d other skin(s) will be re-pointed to the original default.' % len(others)))
    else: out.append(('info', 'Skin %s will be overwritten in place. The default and all other skins stay untouched.' % target))
    if h['missing']:
        out.append(('warn', 'Skins in your ID list with no complete Blueprints in the folder: %s. Extract their _ChildBP/_ShowBP/_LikeBP too, or they will inherit the swapped default and can crash the lobby.' % ', '.join(h['missing'])))
    if h['unlisted']:
        out.append(('warn', 'Skins found in the folder but not in your ID list (new skins?): %s. They will be handled; update the ID list so future warnings stay accurate.' % ', '.join(h['unlisted'])))
    if h['partial']:
        out.append(('warn', 'Incomplete Blueprint sets: %s.' % '; '.join('%s missing %s' % (s, '/'.join(m)) for s, m in h['partial'].items() if s != '001')))
    return out

def run_scratch(args, log=print):
    """GUI-friendly wrapper: -> (ok, error message or '')"""
    try: return bool(scratch_build(args, log)), ''
    except SystemExit as e: return False, str(e)
    except Exception as e: return False, '%s: %s' % (type(e).__name__, e)

def sub_of(path):
    """folder of a Blueprint below its skin folder: '' for 1024001/1024001_ChildBP, 'CrowStorm/' for Hela's 1024001/CrowStorm/1024001_CrowStorm_ChildActor_BP"""
    m = re.search(r'/Characters/\d{4}/\d{7}/((?:[^/]+/)*)[^/]+$', path.replace('\\', '/'))
    return m.group(1) if m else ''

def write(out_dir, char, skin, name, uasset, uexp_src, sub=''):
    if uasset is None: raise RuntimeError('nothing to write for %s (the Blueprint has no name to change: %s)' % (name, os.path.basename(uexp_src)))
    d = os.path.join(out_dir, 'Marvel', 'Content', 'Marvel', 'Characters', char, skin, *[x for x in sub.split('/') if x])
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, name + '.uasset'), 'wb').write(uasset)
    shutil.copyfile(uexp_src[:-7] + '.uexp', os.path.join(d, name + '.uexp'))

def skin_common_assets(vanilla, char, skin):
    """Per-skin assets kept OUTSIDE the skin's own folder, e.g. Hela's Characters/Common/Transformation/1024/Skins/1024503/ (limb / bone-fracture cues of her ultimate).
    -> [(path, relative folder below Characters/, package name from the file's own header)] for every asset of that skin folder that is not a texture"""
    out = []
    for p in glob.glob(os.path.join(vanilla, '**', 'Characters', 'Common', '*', char, 'Skins', char + skin, '**', '*.uasset'), recursive=True):
        q = p.replace('\\', '/')
        if '/MergeTexture/' in q or os.path.basename(q).startswith('T_') or not os.path.exists(p[:-7] + '.uexp'): continue
        out.append((p, q.split('/Characters/', 1)[1]))
    return sorted(out)

def swap_common_assets(a, char, D, S, log=print):
    """The game picks these by skin ID, so the replaced skin's folder gets the new skin's assets under its own names (nothing else references them by name).
    Names of the copied assets are renamed S -> D; references to anything not copied (textures...) are left pointing at the new skin's own."""
    src = skin_common_assets(a.vanilla, char, S[len(char):]); dst = skin_common_assets(a.vanilla, char, D[len(char):])
    if not dst: return 0
    if not src: log('CUE skin %s has no per-skin assets of its own in Characters/Common (%d of the replaced skin stay as they are)' % (S[len(char):], len(dst))); return 0
    pmap, bmap = {}, {}
    for p, rel in src:
        b, h = parse(p); old = h['pkgname']; new = old.replace('/' + S + '/', '/' + D + '/'); ob = old.rsplit('/', 1)[-1]; nb = ob.replace(S, D)
        new = new.rsplit('/', 1)[0] + '/' + nb; pmap[old] = new
        if ob != nb: bmap[ob] = nb
    def f(n):
        if n in pmap: return pmap[n]
        for ob, nb in bmap.items():
            if n == ob or n == ob + '_C' or n == 'Default__' + ob + '_C': return n.replace(ob, nb, 1)
        return n
    n = 0
    for p, rel in src:
        data = rewrite_asset(p, f, f)
        if data is None: log('CUE %s: nothing to rename - skipped' % os.path.basename(p)); continue
        dpath = os.path.join(a.out, 'Marvel', 'Content', 'Marvel', 'Characters', *(rel.replace('/' + S + '/', '/' + D + '/').rsplit('/', 1)[0].split('/')), os.path.basename(p).replace(S, D))
        os.makedirs(os.path.dirname(dpath), exist_ok=True); open(dpath, 'wb').write(data); shutil.copyfile(p[:-7] + '.uexp', dpath[:-7] + '.uexp'); n += 1
    log('CUE %d per-skin asset(s) (%s...) <- skin %s: its own limb / fracture effects of the ultimate now play for the replaced skin' % (n, os.path.basename(src[0][0])[:-7], S[len(char):]))
    return n

def scratch_build(a, log=print):
    # a.target = the skin that gets replaced ('001' = the default skin, the original behaviour; or any other skin number).
    # Replacing the default needs the BQ copies + re-pointing of every other skin (they all inherit from the default).
    # Replacing any other skin is a plain in-place replacement: nothing inherits from a normal skin.
    tgt = getattr(a, 'target', None) or '001'; is_default = tgt == '001'; follow = is_default and bool(getattr(a, 'follow', False))
    char = a.char; D = char + tgt; S = char + a.new_skin
    if a.new_skin == tgt: sys.exit('the new skin and the skin to replace are the same (%s)' % tgt)
    bps, tabs = scan_vanilla(a.vanilla)
    skins = sorted({k[1] for k in bps if k[0] == char})
    log('hero %s: skins with Blueprints found: %s' % (char, ', '.join(skins) or 'none'))
    for k in KINDS:
        for need in dict.fromkeys(('001', a.new_skin) if is_default else (tgt, a.new_skin)):
            if (char, need, k) not in bps: sys.exit('missing vanilla %s%s_%sBP (.uasset + .uexp) for skin %s' % (char, need, k, need))
    if a.sfx_skin and not a.no_sfx and a.sfx_skin.lower() not in ('default', 'd', '001'):
        have = sound_skins(a.vanilla, char, tabs)
        if a.sfx_skin not in have:
            sys.exit('skin %s has no sounds in your extraction. Skins whose sounds can be used for hero %s: %s' % (a.sfx_skin, char, ', '.join(have) or 'none'))
    dflt = re.compile(r'^/Game/Marvel/Characters/%s/%s/(?:[^/]+/)*%s_%s$' % (char, D, D, BP_STEM))      # the default's own Blueprints, also those in a sub folder (Hela: CrowStorm/)
    to_bq = (lambda n: to_bq_name(n) if dflt.match(n) else n) if is_default else (lambda n: n)
    if is_default:
        # 1) BQ copies of the original default Blueprints
        for k in sorted(k for (c_, s_, k) in bps if c_ == char and s_ == '001'):
            src = bps[(char, '001', k)]
            bq = rewrite_asset(src, to_bq)
            if bq is None: log('BQ  %s: does not name the default - no copy needed' % stem_of(src)); continue
            write(a.out, char, D, '%s_%s' % (D, to_bq_name(stem_of(src))), bq, src, sub_of(src))   # own package + any other default BP it references -> BQ
        log('BQ  copies of the original default Child/Show/Like')
        # 2) re-point every other skin's Blueprints at the BQ copies (not when the other skins should follow the swap: they then keep inheriting the new default)
        n_rep = 0
        if follow: log('BP  other skins are not re-pointed: they inherit the swapped default and take its look')
        for (c, skin, k), src in sorted(bps.items()):
            if c != char or skin == '001' or follow: continue
            out = rewrite_asset(src, to_bq)
            if out is None: log('     skin %s %sBP does not reference the default - not needed' % (skin, k)); continue
            write(a.out, char, char + skin, '%s%s_%s' % (char, skin, stem_of(src)), out, src, sub_of(src)); n_rep += 1
        if not follow: log('BP  re-pointed %d Blueprint files of %d other skins' % (n_rep, len([s for s in skins if s != '001'])))
    else:
        log('BP  replacing skin %s in place - the default and every other skin stay untouched' % tgt)
    # 3) new default Blueprints = the new skin's, renamed to the default identity
    parts = {p.strip().lower() for p in (a.replace or '').split(',')} - {'none', ''}
    extras = sorted(k for (c_, s_, k) in bps if c_ == char and s_ == tgt and k not in KINDS and (char, a.new_skin, k) in bps)
    lost = sorted(k for (c_, s_, k) in bps if c_ == char and s_ == tgt and k not in KINDS and (char, a.new_skin, k) not in bps)
    def keep_parented(k):      # the default's own copy of this extra Blueprint (a summoned actor) keeps its look but must inherit the ORIGINAL default (BQ), whose layout it was made for
        src = bps[(char, tgt, k)]; own_pkg = '/Game/Marvel/Characters/%s/%s/%s%s_%s' % (char, D, sub_of(src), D, stem_of(src))
        out = rewrite_asset(src, lambda n: n if n == own_pkg else to_bq(n))
        if out is not None: write(a.out, char, D, '%s_%s' % (D, stem_of(src)), out, src, sub_of(src)); log('BP  %s: kept, now inheriting the original default' % stem_of(src))
    if lost and is_default:
        for k in lost: keep_parented(k)
        log('BP  note: skin %s has no %s of its own - the default\'s copy stays as in the game (re-pointed to the original default)' % (a.new_skin, ', '.join(lost)))
    elif lost: log('BP  note: skin %s has no %s of its own, so %s stays as it is in the game' % (a.new_skin, ', '.join(lost), 'that part'))
    # every Blueprint of the new skin that becomes the default's (Child/Show/Like and e.g. Hela's CrowStorm actor) is renamed the same way in ALL of them,
    # so the ChildBP no longer points at the new skin's own CrowStorm actor but at the default's (which the game spawns for the ultimate)
    ren_pkg, ren_cls = {}, []
    for k in list(KINDS) + extras:
        if k.split('_')[0].lower() not in parts: continue
        s_src = bps[(char, a.new_skin, k)]; s_d, s_n = stem_of(bps[(char, tgt, k)]), stem_of(s_src)
        if len(s_d) != len(s_n): continue
        ren_pkg['/Game/Marvel/Characters/%s/%s/%s%s_%s' % (char, S, sub_of(s_src), S, s_n)] = '/Game/Marvel/Characters/%s/%s/%s%s_%s' % (char, D, sub_of(bps[(char, tgt, k)]), D, s_d)
        ren_cls.append((re.compile(r'^(Default__)?%s_%s_C$' % (S, re.escape(s_n))), '%s_%s_C' % (D, s_d)))
    parents = []                                                     # build log only: the skins the new skin's Blueprints derive from (004 -> 002), each with the skin it derives from
    if is_default:
        c_ = a.new_skin
        while len(parents) < 4:
            p_ = skin_parent(a.vanilla, char, c_)
            if not p_ or p_ == tgt or p_ == a.new_skin or any(p_ == x[1] for x in parents): break
            parents.append((c_, p_)); c_ = p_
    for k in list(KINDS) + extras:
        if k.split('_')[0].lower() not in parts: log('BP  %s: default left unchanged (--replace)' % k); continue
        src = bps[(char, a.new_skin, k)]; sd, sn = stem_of(bps[(char, tgt, k)]), stem_of(src)
        if len(sd) != len(sn):
            if k in KINDS: sys.exit('the default skin\'s %s Blueprint is named %s_%s but skin %s\'s is %s_%s - names of different length cannot be swapped yet' % (k, D, sd, a.new_skin, S, sn))
            log('BP  %s: names differ in length (%s / %s) - left unchanged' % (k, sd, sn))
            if is_default: keep_parented(k)
            continue
        dsub = sub_of(bps[(char, tgt, k)])
        def f(n):
            n = to_bq(n)
            if n in ren_pkg: return ren_pkg[n]
            for rx, nn in ren_cls:
                m = rx.match(n)
                if m: return (m.group(1) or '') + nn
            return n
        pkg = lambda n, f=f: f(n)
        nbp = rewrite_asset(src, f, pkg)
        if nbp is None: log('BP  %s: skin %s\'s Blueprint has nothing to rename (%s) - default left unchanged' % (sd, a.new_skin, src.replace('\\', '/').split('/Characters/')[-1])); continue
        write(a.out, char, D, '%s_%s' % (D, sd), nbp, src, dsub)
        log('BP  %s <- vanilla skin %s' % (sd, a.new_skin) if is_default else 'BP  %s_%s <- vanilla skin %s' % (D, sd, a.new_skin))
        if is_default:
            log('ANIM %s of skin %s refers to: %s' % (sd, a.new_skin, anim_refs(src)))
            for ch_, p_ in parents + [(None, tgt)]:                 # the Blueprints it derives from may name the animation assets instead (the last one is the original default)
                if (char, p_, k) in bps: log('ANIM %s of skin %s (%s) refers to: %s' % (stem_of(bps[(char, p_, k)]), p_, 'the original default' if ch_ is None else 'parent of skin ' + ch_, anim_refs(bps[(char, p_, k)])))
    # swap_common_assets(a, char, D, S, log)   # not used: a mod known to work does not need the per-skin Transformation cues
    # 4) sounds - from --sfx-skin (default: the new skin). Two places can hold them: the skin's SoundTable and the
    #    skin-tagged sound notifies inside the default skin's animation files. Both are swapped when present.
    sfx = a.sfx_skin or a.new_skin
    if a.no_sfx or sfx.lower() in ('default', 'd', '001') or sfx == tgt:
        log('SFX kept: the default skin keeps its own sounds' if is_default else 'SFX kept: skin %s keeps its own sounds' % tgt)
    else:
        did = False
        if not is_default and (char, tgt) not in tabs:
            log('     note: skin %s has no SoundTable of its own in the game, so the one written for it is probably never used - its sounds come from the default skin (sound table / animation sounds it inherits). Only replacing the DEFAULT skin changes those.' % tgt)
        if (char, sfx) in tabs:
            src = tabs[(char, sfx)]; X = char + sfx
            pk = '/Game/Marvel/Characters/%s/%s/%s_SoundTable' % (char, X, X)
            def f(n):
                if n == pk: return '/Game/Marvel/Characters/%s/%s/%s_SoundTable' % (char, D, D)
                return D + '_SoundTable' if n == X + '_SoundTable' else n
            st = rewrite_asset(src, f)
            if st is None: log('SFX skin %s SoundTable (%s) holds no name to rename - it could not be written as the default\'s SoundTable' % (sfx, os.path.basename(src)), )
            else:
                write(a.out, char, D, D + '_SoundTable', st, src)
                log('SFX default SoundTable <- skin %s SoundTable (its sound events become the default skin\'s)' % sfx if is_default else 'SFX skin %s SoundTable <- skin %s SoundTable (its sound events become skin %s\'s)' % (tgt, sfx, tgt)); did = True
        if anim_tag(sound_info(a.vanilla, char), int(sfx)):
            swap_animation_sounds(a, char, sfx, log); did = True
            swap_costume_sounds(a, char, sfx, log)
            swap_breath(a, char, sfx, log)
        if char in GAS_ROWS and swap_gas_table(a, char, sfx, log): did = True     # Punisher team-up primary fire
        if not did:
            have = sound_skins(a.vanilla, char, tabs)
            if a.sfx_skin: sys.exit('skin %s has no sounds in your extraction. Skins whose sounds can be used for hero %s: %s' % (sfx, char, ', '.join(have) or 'none'))
            log('SFX skin %s has no sounds of its own (no SoundTable, no tagged animation sounds), so the %s keeps its sounds; nothing to swap' % (a.new_skin, 'default skin' if is_default else 'skin ' + tgt))
            if sound_info(a.vanilla, char)['assets'] == 0:
                log('     note: your folder has no %s001/Animations or %s001/Weapons files - extract them to be able to swap sounds that live in animations' % (char, char))
    # 5) completeness report
    if a.ids:
        want = [s for s in read_ids(a.ids, char)]
        miss = [s for s in want if not all((char, s[4:], k) in bps for k in KINDS)]
        if miss: log('!!  skins listed for this hero that have no/partial Blueprints in your extraction: %s\n    Extract <skin>_ChildBP/_ShowBP/_LikeBP for them too, otherwise those skins will inherit the swapped default.' % ', '.join(miss))
        else: log('OK  every listed skin has its Blueprints in the extraction')
    return check_output(a.out, char, log, tgt)

# ---------------------------------------------------------------- MVP scene (experimental)
# The MVP scene of a skin is a set of per-skin assets (level sequence LS_<skin>30X_MVP, its animation MVP_<skin>30X, weapon animations,
# weapon meshes, the VFX shell mesh, the end picture T_MVP_<skin> and its post-process material MI_MVP_<skin>_PP). To show skin S's MVP
# on skin D, every file of S's set is written under D's names. Only references to files of that set are renamed; everything else
# (shared Niagara systems, light/controller Blueprints, the skin's own meshes and materials) keeps pointing where it did.
MVP_EXT = re.compile(r'\.(uasset|umap|uexp|ubulk|uptnl)$', re.I)
IS_PKG = lambda p: p.lower().endswith(('.uasset', '.umap'))

def mvp_files(mvp_dir, sid):
    """relative paths (forward slashes) of the MVP files that belong to skin id sid (7 digits)"""
    out = []; pat = re.compile(r'(?<!\d)%s(?!\d)' % sid)
    for root, _, files in os.walk(mvp_dir):
        for f in files:
            if not MVP_EXT.search(f): continue
            rel = os.path.relpath(os.path.join(root, f), mvp_dir).replace(os.sep, '/')
            if pat.search(rel) and re.search(r'mvp', rel, re.I): out.append(rel)
    return sorted(out)

def mvp_variants(files, sid):
    return sorted({m.group(1) for f in files for m in re.finditer(r'(?<!\d)%s(\d{3})(?!\d)' % sid, f)})

def mvp_plan(src_files, dst_files, S, D):
    """-> (pairs [(old rel, new rel)], note) ; the variants (301, 305...) of S are mapped in order onto the variants D has"""
    sv, dv = mvp_variants(src_files, S), mvp_variants(dst_files, D)
    if not dst_files: return [], 'skin %s has no MVP scene of its own, nothing to replace' % D
    if not src_files: return [], 'skin %s has no MVP scene, nothing to copy' % S
    vm = dict(zip(sv, dv)); pairs = []; skipped = [v for v in sv if v not in vm]
    for f in src_files:
        mm = re.search(r'(?<!\d)%s(\d{3})(?!\d)' % S, f)
        if mm and mm.group(1) not in vm: continue
        n = re.sub(r'(?<!\d)%s(\d{3})(?!\d)' % S, lambda m: D + vm[m.group(1)], f)
        n = re.sub(r'(?<!\d)%s(?!\d)' % S, D, n)
        pairs.append((f, n))
    note = ''
    if sv and dv and (len(sv) != len(dv) or sv != dv): note = 'MVP variants of %s %s -> %s %s%s' % (S, ','.join(sv), D, ','.join(dv), (' (left out: ' + ','.join(skipped) + ')') if skipped else '')
    return pairs, note

def mvp_scene_plan(mvp_dir, char, S, D, num=None):
    """Full-scene plan. A skin's own MVP is a scene named <owner skin><MVP number> (e.g. 1048301306): animation, props, environment,
    map. A recolor plays its parent's scene through its own LS_<skin><number>_MVP. Every file of the chosen scene is written under
    the target's names (<target skin><its number>). -> (pairs [(old rel, new rel)], note, alias [(old rel, new rel) dropped but still renamed in references])"""
    allf = []
    for root, _, fs in os.walk(mvp_dir):
        for f in fs:
            if MVP_EXT.search(f): allf.append(os.path.relpath(os.path.join(root, f), mvp_dir).replace(os.sep, '/'))
    allf.sort()
    ls = lambda sid: sorted({m.group(1) for f in allf for m in [re.search(r'LS_%s(\d{3})_MVP\.uasset$' % sid, f)] if m})
    tok = lambda t: re.compile(r'(?<!\d)%s(?!\d)' % t)
    svs, dvs = ls(S), ls(D); sfiles = mvp_files(mvp_dir, S)
    if not dvs and not mvp_files(mvp_dir, D): return [], 'skin %s has no MVP scene of its own, nothing to replace' % D, []
    if not svs and not sfiles: return [], 'skin %s has no MVP scene, nothing to copy' % S, []
    sN = num or next((v for v in svs if v != '301'), svs[0] if svs else '301')
    dN = next((v for v in dvs if v != '301'), dvs[0] if dvs else '301')
    owner = S
    for f in ([] if num else allf):
        m = re.search(r'Animations/Mvp/MVP_(%s\d{3})%s\.uasset$' % (char, sN), f, re.I)
        if m: owner = m.group(1); break
    Ts, Ss, Td = owner + sN, S + sN, D + dN
    dst = {}; alias = []
    if owner != S:
        for f in allf:
            if tok(Ts).search(f):
                n = tok(owner).sub(D, tok(Ts).sub(Td, f)); dst[n] = f
    for f in sfiles + [f for f in allf if tok(Ss).search(f)]:
        if re.search(r'(?<!\d)%s\d{3}(?!\d)' % S, f) and not tok(Ss).search(f): continue     # another MVP number of the same skin
        n = tok(S).sub(D, tok(Ss).sub(Td, f))
        if n in dst and dst[n] != f: alias.append((dst[n], n))
        dst[n] = f
    # The scene's background (environment, map) is not copied: the game keeps showing the target's own background, and a copied
    # map/environment is the most likely thing to break the lobby. Files left out are NOT renamed in references, so those keep pointing at the original ones.
    dst = {n: f for n, f in dst.items() if not re.search(r'/(Environment|Maps)/', f) }
    pairs = sorted((f, n) for n, f in dst.items())
    note = 'scene %s%s (%s) -> %s: %d file(s), without its background' % (S, sN, 'owned by skin %s' % owner if owner != S else 'its own', Td, len(pairs))
    return pairs, note, alias

def skin_parent(vanilla, char, skin):
    """the skin whose ChildBP this skin's ChildBP derives from ('304' for a recolor of skin 304), '' when unknown"""
    ps = glob.glob(os.path.join(vanilla, '**', 'Characters', char, char + skin, '%s%s_ChildBP.uasset' % (char, skin)), recursive=True)
    if not ps: return ''
    b, h = parse(ps[0]); ex, im = exports(b, h), imports_full(b, h)
    for e in ex:
        n = nm(h, e['name'])
        if n.endswith('_C') and not n.startswith('Default__') and e['sup'] < 0:
            o = im[-e['sup'] - 1]
            while o['outer'] < 0: o = im[-o['outer'] - 1]
            m = re.match(r'^/Game/Marvel/Characters/%s/%s(\d{3})/' % (char, char), nm(h, o['on']))
            return m.group(1) if m and m.group(1) != skin else ''
    return ''

_FAMILY = None
def _family():
    """recolor -> parent skin per hero, from the community skin list (skin_parents.json); used when the game files do not show the parent"""
    global _FAMILY
    if _FAMILY is None:
        try: _FAMILY = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'skin_parents.json')))
        except Exception: _FAMILY = {}
    return _FAMILY

def mvp_chain(vanilla, char, skin):
    """[skin, its parent, the parent's parent...] - a recolor has no MVP scene of its own, its parent's is the one the game shows. The default skin (001) is not used."""
    seq = [skin]
    while len(seq) < 5:
        p = skin_parent(vanilla, char, seq[-1])
        if not p or p == '001': p = _family().get(char, {}).get(seq[-1], '') or p       # built on the default in the game files: the community list knows the real parent
        if not p or p == '001' or p in seq: break
        seq.append(p)
    return seq

def swap_mvp(out, mvp_dir, char, new_skin, target, log=print, sources=None):
    D = char + target
    S = char + new_skin
    if not mvp_files(mvp_dir, S):
        for alt in (sources or [])[1:]:
            if alt == new_skin: continue
            if mvp_files(mvp_dir, char + alt):
                log('MVP skin %s is a recolor without an MVP scene - using its parent skin %s' % (S, char + alt)); S = char + alt; break
    else:
        # a recolor that only has the plain 301 scene while its parent skin has a special MVP scene plays the parent's scene in the game
        lsn = lambda sk: {m.group(1) for f in glob.glob(os.path.join(mvp_dir, '**', 'LS_%s*_MVP.uasset' % sk), recursive=True) for m in [re.search(r'LS_%s(\d{3})_MVP\.uasset$' % sk, f)] if m}
        if lsn(S) <= {'301'}:
            for alt in (sources or [])[1:]:
                if alt != new_skin and lsn(char + alt) - {'301'}:
                    log('MVP skin %s only has the plain scene - using the special MVP scene of its parent skin %s' % (S, char + alt)); S = char + alt; break
    pk = lambda rel: '/Game/' + re.sub(r'^Marvel/Content/', '', re.sub(r'\.[^./]+$', '', rel))
    pairs, note, alias = mvp_scene_plan(mvp_dir, char, S, D)
    if not pairs: log('MVP %s' % (note or 'nothing found')); return 0
    # A scene run by the game's Python script that has no Scene/BG_ asset lives in its own map (camera, lights): the default's map has none of that and the game crashes.
    def python_ls(o):
        if not (IS_PKG(o) and re.search(r'/LS_[^/]*_MVP\.uasset$', o)): return False
        try: b, h = parse(os.path.join(mvp_dir, o)); return any('PyShowActorLevelSequenceDirector' in x for x in h['names'])
        except Exception: return False
    special = {m.group(1) for o, _ in pairs for m in [re.search(r'/LS_\d{7}(\d{3})_MVP\.uasset$', o)] if m} - {'301'}     # the plain 301 scene plays in the default's own map
    if special and any(python_ls(o) for o, _ in pairs) and not any('/Scene/BG_' in o for o, _ in pairs):
        log('MVP scene of skin %s needs its own map and the game\'s Python script (the game would crash on the default skin) - MVP left unchanged' % S); return 0
    log('MVP %s' % note)
    pmap = {}; lmap = {}
    for o, n in pairs + alias:
        if not IS_PKG(o): continue
        pmap[pk(o).lower()] = pk(n); lmap[os.path.basename(o).rsplit('.', 1)[0]] = os.path.basename(n).rsplit('.', 1)[0]
    leaves = sorted(lmap, key=len, reverse=True)
    def f(nm):
        # (a sequence director made with the game's Python tool is left as it is: its Python class provides functions such as ResolveToShowCamera that the plain director lacks)
        if nm.lower() in pmap: return pmap[nm.lower()]
        for pre in ('Default__', ''):
            base = nm[len(pre):] if nm.startswith(pre) else None
            if base is None: continue
            for lf in leaves:
                if base == lf or base.startswith(lf + '_'): return pre + lmap[lf] + base[len(lf):]
        return nm
    n_ok = 0
    for o, n in pairs:
        sp, dp = os.path.join(mvp_dir, o), os.path.join(out, n); os.makedirs(os.path.dirname(dp), exist_ok=True)
        if IS_PKG(o):
            data = rewrite_asset(sp, f, f)
            open(dp, 'wb').write(data if data is not None else open(sp, 'rb').read()); n_ok += 1
        else: shutil.copyfile(sp, dp)
    log('MVP %d asset(s) of skin %s written as skin %s\'s MVP scene' % (n_ok, S, D))
    return n_ok

# ---------------------------------------------------------------- MVP swap through the game's own MVP table (UIHeroMVPTable)
# Every MVP scene is a row of UIHeroMVPTable (<skin><MVP number>, e.g. 1048304309). A row lists, per skin item, the level sequence, the lobby id,
# the map and the dark-background flag the game plays. The default skin's MVP is the entry of skin 1048001 in row 1048001301. Pointing that entry
# at the same settings as skin X's entry makes the default play X's own scene - sequence, map, background - with no file copied and nothing renamed.
def _fstr_at(u, o):
    n = struct.unpack_from('<i', u, o)[0]
    if n == 0: return '', 4
    if n < 0: return u[o + 4:o + 4 + (-n) * 2 - 2].decode('utf-16le'), 4 + (-n) * 2
    return u[o + 4:o + 4 + n - 1].decode('latin1'), 4 + n

def mvp_table_entries(doc):
    """[(row name, {field: {value, span}})] of every SkinBindList entry of the table's JSON dump; '_start'/'_end' = the entry's bytes including its small property header"""
    out = []
    dt = doc['exports'][0]['data_table']
    for row in dt['rows']:
        for f in row['fields']:
            if f['name'] == 'SkinBindList' and f['value'].get('kind') == 'array':
                pos = f['span'][0] + 4                        # after the element count
                for it in f['value']['items']:
                    fl = {x['name']: x for x in it['fields']}
                    fl['_start'] = pos; fl['_end'] = it['fields'][-1]['span'][1]; pos = fl['_end']
                    out.append((row['name'], fl))
    return out

def mvp_table_pick(ents, char, skin, special_only=False):
    """the entry the game plays for this skin: its special MVP scene (MVP number other than 301) if it has one, else its plain 301 scene"""
    ids = {char + skin, 'ps' + char + skin}
    mine = [(rn, fl) for rn, fl in ents if 'SkinItemID' in fl and fl['SkinItemID']['value'].get('value') in ids]
    special = sorted((x for x in mine if x[0][-3:] != '301'), key=lambda x: x[0]); plain = sorted((x for x in mine if x[0][-3:] == '301'), key=lambda x: x[0])   # (a hero can have several entries in one row: sort by row name only)
    return (special or ([] if special_only else plain) or [None])[0]

MVP_KEYS = ['LevelSequencePlayStyle', 'LobbyID', 'Level', 'HeroShapeID', 'MVPActorClass', 'ShowDarkBg']

def mvp_table_plan(ents, char, new_skin, target, sources=None, log=print):
    """-> (default's entry, entry to copy) or None"""
    D = char + target
    dst = next(((rn, fl) for rn, fl in ents if rn == D + '301' and fl['SkinItemID']['value'].get('value') == D), None)
    if not dst: log('MVP skin %s has no MVP entry in the game\'s table - MVP left unchanged' % D); return None
    chain = sources or [new_skin]; src = None
    # the skin's own special scene first, then the special scene of its parent skin (a recolor plays its parent's MVP), then the plain scene
    for sk in chain:
        src = mvp_table_pick(ents, char, sk, True)
        if src: break
    if not src:
        for sk in chain:
            src = mvp_table_pick(ents, char, sk)
            if src: break
    if not src: log('MVP skin %s has no MVP entry in the game\'s table - MVP left unchanged' % (char + new_skin)); return None
    for _, fl in (dst, src):
        if any(k not in fl for k in MVP_KEYS) or not all(fl[MVP_KEYS[i]]['span'][1] == fl[MVP_KEYS[i + 1]]['span'][0] for i in range(len(MVP_KEYS) - 1)):
            log('MVP the game\'s MVP table has an unexpected layout - MVP left unchanged'); return None
    return dst, src

def build_mvp_table(out, mvp_dir, records, log=print):
    """Writes the game's MVP table to `out` with one edit per record {char, skin, target, sources}: the default skin's entry becomes a copy of the chosen skin's entry
    (its own property header, then the default's SkinItemID, then the settings), so the game plays that skin's own scene, map and background. Returns the number of edits."""
    uas = glob.glob(os.path.join(mvp_dir, '**', 'UIHeroMVPTable.uasset'), recursive=True); js = os.path.join(mvp_dir, 'UIHeroMVPTable.json')
    if not uas or not os.path.exists(js): log('MVP the game\'s MVP table could not be read - MVP left unchanged'); return 0
    doc = json.load(open(js, encoding='utf8')); ents = mvp_table_entries(doc); ex0 = doc['exports'][0]
    ua = uas[0]; b, h = parse(ua); u = open(os.path.splitext(ua)[0] + '.uexp', 'rb').read(); ex = exports(b, h); hdr = h['hdrsize']; bulk_pos = h['tail'] + 76
    if not (len(ex) == 1 and ex[0]['off'] == ex0['serial_offset'] and ex[0]['size'] == ex0['serial_size'] and ex[0]['size'] == len(u) - 4
            and struct.unpack_from('<q', b, bulk_pos)[0] == hdr + len(u) - 4):
        log('MVP the MVP table file does not match its dump (game updated?) - MVP left unchanged'); return 0
    edits = {}
    for r in records:
        pl = mvp_table_plan(ents, r['char'], r['skin'], r['target'], r.get('sources'), log)
        if not pl: continue
        (drn, d), (srn, sf) = pl; D = r['char'] + r['target']
        ok = all(fl['_start'] >= hdr and fl['_end'] <= hdr + len(u) - 4 for fl in (d, sf))
        for fl, want in ((d, D), (sf, sf['SkinItemID']['value']['value'])):
            ok = ok and _fstr_at(u, fl['SkinItemID']['span'][0] - hdr)[0] == want
        if not ok: log('MVP the MVP table file does not match its dump (game updated?) - MVP left unchanged'); return 0
        hd = lambda fl: u[fl['_start'] - hdr:fl['SkinItemID']['span'][0] - hdr]
        new = hd(sf) + u[d['SkinItemID']['span'][0] - hdr:d['SkinItemID']['span'][1] - hdr] + u[sf['LevelSequencePlayStyle']['span'][0] - hdr:sf['ShowDarkBg']['span'][1] - hdr]
        edits[d['_start']] = (d['_end'], new)
        lvl = sf['Level']['value'].get('path', '').rsplit('/', 1)[-1].split('.')[0] or 'the shared MVP map'
        log('MVP skin %s now plays the MVP scene of skin %s (scene %s, %s)' % (D, re.sub(r'^ps', '', sf['SkinItemID']['value']['value']), srn, lvl))
    if not edits: return 0
    nu = bytearray(u)
    for st in sorted(edits, reverse=True):                       # from the end of the file: the earlier offsets stay valid
        en, new = edits[st]; nu[st - hdr:en - hdr] = new
    nu = bytes(nu); delta = len(nu) - len(u); nb = bytearray(b)
    struct.pack_into('<q', nb, h['expoff'] + 28, ex[0]['size'] + delta)
    struct.pack_into('<q', nb, bulk_pos, hdr + len(nu) - 4)
    dp = os.path.join(out, 'Marvel/Content/Marvel/Data/DataTable/UI/HeroSkin/UIHeroMVPTable'); os.makedirs(os.path.dirname(dp), exist_ok=True)
    open(dp + '.uasset', 'wb').write(bytes(nb)); open(dp + '.uexp', 'wb').write(nu)
    return len(edits)


def build_skin_table(out, tdir, records, log=print):
    """Writes the game's UISkinTable to `out`: the default skin's row takes the chosen skin's LobbyID and SkinLevel, so the hero profile's Costumes page shows that skin's own
    background (its Lobby map) instead of the generic '00_skin' scene. Returns the number of rows changed."""
    uas = glob.glob(os.path.join(tdir, '**', 'UISkinTable.uasset'), recursive=True); js = os.path.join(tdir, 'UISkinTable.json')
    if not uas or not os.path.exists(js): log('BG the game\'s skin table could not be read (%s) - background left unchanged' % ('file not extracted' if not uas else 'no JSON dump')); return 0
    doc = json.load(open(js, encoding='utf8')); ua = uas[0]; b, h = parse(ua); u = open(os.path.splitext(ua)[0] + '.uexp', 'rb').read(); ex = exports(b, h); hdr = h['hdrsize']; bulk_pos = h['tail'] + 76
    ex0 = doc['exports'][0]
    if not (len(ex) == 1 and ex[0]['off'] == ex0['serial_offset'] and ex[0]['size'] == ex0['serial_size'] and ex[0]['size'] == len(u) - 4
            and struct.unpack_from('<q', b, bulk_pos)[0] == hdr + len(u) - 4):
        log('BG the skin table file does not match its dump (game updated?) - background left unchanged'); return 0
    rows = {}
    for r in ex0['data_table']['rows']:
        f = {x['name']: x for x in r['fields']}
        if 'SkinItemID' in f and 'LobbyID' in f and 'SkinLevel' in f and f['LobbyID']['span'][1] == f['SkinLevel']['span'][0]:
            rows.setdefault(f['SkinItemID']['value'].get('value'), []).append((r['name'], f))
    edits = {}; done = 0
    for r in records:
        D = r['char'] + r['target']; dst = next(((n, f) for n, f in rows.get(D, []) if n == D + '0'), None)
        if not dst: log('BG skin %s has no row in the game\'s skin table - background left unchanged' % D); continue
        src = None
        for sk in (r.get('sources') or [r['skin']]):
            for n, f in rows.get(r['char'] + sk, []):
                lid = f['LobbyID']['value'].get('value', '')
                if n == r['char'] + sk + '0' and lid and lid != '00_skin' and f['SkinLevel']['value'].get('path'): src = (n, f, lid); break
            if src: break
        if not src: log('BG skin %s has no costume-page background of its own in the game\'s table - background left unchanged' % (r['char'] + r['skin'])); continue
        n, f, lid = src; d = dst[1]
        ok = _fstr_at(u, f['LobbyID']['span'][0] - hdr)[0] == lid and _fstr_at(u, d['LobbyID']['span'][0] - hdr)[0] == d['LobbyID']['value'].get('value', '') and d['LobbyID']['value'].get('value') and d['SkinLevel']['value'].get('path')
        if not ok: log('BG the skin table file does not match its dump (game updated?) - background left unchanged'); return 0
        edits[d['LobbyID']['span'][0]] = (d['SkinLevel']['span'][1], u[f['LobbyID']['span'][0] - hdr:f['SkinLevel']['span'][1] - hdr])
        log('BG skin %s now uses the Costumes-page background of skin %s (%s, %s)' % (D, n[:-1][len(r['char']):], lid, f['SkinLevel']['value']['path'].rsplit('/', 1)[-1].split('.')[0])); done += 1
    if not done: return 0
    nu = bytearray(u)
    for st in sorted(edits, reverse=True):
        en, new = edits[st]; nu[st - hdr:en - hdr] = new
    nu = bytes(nu); delta = len(nu) - len(u); nb = bytearray(b)
    struct.pack_into('<q', nb, h['expoff'] + 28, ex[0]['size'] + delta); struct.pack_into('<q', nb, bulk_pos, hdr + len(nu) - 4)
    dp = os.path.join(out, 'Marvel/Content/Marvel/Data/DataTable/HeroGallery/UISkinTable'); os.makedirs(os.path.dirname(dp), exist_ok=True)
    open(dp + '.uasset', 'wb').write(bytes(nb)); open(dp + '.uexp', 'wb').write(nu)
    return done

def _voice_specs(doc):
    """{SkinItemID: {'voice': VoiceTable, 'sculpts': [(VoiceItem, BreathItem), ...], 'kawaii': KawaiiCollisionAssetInBattle of the first sculpt, 'acc': AccessorySocketConfig}}
    from the toolkit JSON dump of MarvelHeroSkinTable. Each entry is (path or '', span); a voice item / table is 20 bytes (two names + an empty sub path)."""
    out = {}
    def fields_of(v):
        return {x['name']: x for x in (v.get('fields') or [])} if isinstance(v, dict) else {}
    def soft(f, fixed=True):
        v = (f or {}).get('value') or {}
        if not (f and f.get('span')): return None
        if fixed and not (v.get('kind') == 'soft_object' and f['span'][1] - f['span'][0] == 20): return None
        return (v.get('path') or first_path(v), f['span'])
    def first_path(v):                                       # a list of soft objects (HeroStateAnimData[0] = /Game/...): the first path inside it
        if isinstance(v, dict):
            for k in ('path', 'value'):
                if isinstance(v.get(k), str) and v[k].startswith('/Game/'): return v[k]
            for x in v.values():
                r = first_path(x)
                if r: return r
        elif isinstance(v, list):
            for x in v:
                r = first_path(x)
                if r: return r
        return ''
    def walk(v):
        if isinstance(v, dict):
            f = fields_of(v)
            if 'SkinItemID' in f and 'VoiceTable' in f:
                sid = (f['SkinItemID'].get('value') or {}).get('value')
                sc = []; kw = None; stt = None
                for n, it in enumerate(((f.get('SculptSpecs') or {}).get('value') or {}).get('items') or []):
                    g = fields_of(it)
                    sc.append((soft(g.get('VoiceItem')), soft(g.get('BreathItem'))))
                    if n == 0: kw = soft(g.get('KawaiiCollisionAssetInBattle')); stt = soft(g.get('HeroStateAnimData'), False)
                if sid and sid not in out: out[sid] = {'voice': soft(f['VoiceTable']), 'sculpts': sc, 'kawaii': kw, 'state': stt, 'acc': soft(f.get('AccessorySocketConfig'), False), 'res': soft(f.get('ResTable'), False)}
            for x in v.values(): walk(x)
        elif isinstance(v, list):
            for x in v: walk(x)
    walk(doc); return out

def _costumes(row, char, chain):
    """per skin of the chain: itself, then the costume its voice belongs to (Loki 004 speaks with 1016502_HeroVoice = Lady Loki)"""
    cands = []
    for sk in chain:
        cands.append(sk); v = (row(char, sk) or {}).get('voice'); m = re.search(r'%s(\d{3})_HeroVoice' % char, (v[0] if v else '') or '')
        if m and m.group(1) not in ('001', sk): cands.append(m.group(1))
    return cands

def build_voice_table(out, tdir, records, log=print):
    """Writes the game's MarvelHeroSkinTable to `out`. A skin's row also holds what makes its model work in battle; the replaced skin's row takes the chosen skin's:
      voice   VoiceTable, VoiceItem, BreathItem - its spoken lines (hero voice, breathing), e.g. Loki's female voice;
      look    KawaiiCollisionAssetInBattle + AccessorySocketConfig + HeroStateAnimData - the collision shapes of its hair/cloth physics, the sockets of its accessories
              and its state animations (death, ultimate...).
              Without them a skin with such physics (Mantis 302) is simulated against the default skin's shapes and blinks / stretches when hit.
    Everything is copied byte for byte from the chosen skin's row (the table already holds those names). Returns the number of skins changed."""
    uas = glob.glob(os.path.join(tdir, '**', 'MarvelHeroSkinTable.uasset'), recursive=True); js = os.path.join(tdir, 'MarvelHeroSkinTable.json')
    if not uas or not os.path.exists(js): log('VOICE the game\'s hero skin table could not be read - voice / physics left unchanged'); return 0
    doc = json.load(open(js, encoding='utf8')); ua = uas[0]; b, h = parse(ua); u = open(os.path.splitext(ua)[0] + '.uexp', 'rb').read(); ex = exports(b, h); hdr = h['hdrsize']; bulk_pos = h['tail'] + 76
    ex0 = doc['exports'][0]
    if not (len(ex) == 1 and ex[0]['off'] == ex0['serial_offset'] and ex[0]['size'] == ex0['serial_size'] and ex[0]['size'] == len(u) - 4):
        log('VOICE the hero skin table file does not match its dump (game updated?) - voice / physics left unchanged'); return 0
    spec = _voice_specs(ex0); edits = {}; done = 0
    def row(c, sk): return spec.get(c + sk) or spec.get('ps' + c + sk)
    def put(dst, src):                                   # dst / src: (path, span); True when the bytes differ and an edit was queued
        if not dst or not src: return False
        if dst[0] and dst[0] == src[0]: return False               # the same asset: nothing to do
        new = bytes(u[src[1][0] - hdr:src[1][1] - hdr])
        if new == bytes(u[dst[1][0] - hdr:dst[1][1] - hdr]): return False
        edits[dst[1][0] - hdr] = (dst[1][1] - hdr, new); return True
    for r in records:
        D = r['char'] + r['target']; d = spec.get(D); changed = []
        if not d: log('VOICE skin %s has no entry in the game\'s hero skin table - left unchanged' % D); continue
        if r.get('voice'):
            s = row(r['char'], r['voice'])
            if not s or not s['voice'] or not d['voice']: log('VOICE skin %s has no voice entry in the game\'s hero skin table - voice left unchanged' % (r['char'] + r['voice']))
            else:
                n0 = len(edits); put(d['voice'], s['voice'])
                for dv, dbr in d['sculpts']:
                    if s['sculpts']: put(dv, s['sculpts'][0][0]); put(dbr, s['sculpts'][0][1])
                if len(edits) > n0: changed.append('voice of skin %s (%s)' % (r['voice'], s['voice'][0].rsplit('/', 1)[-1].split('.')[0]))
                else: log('VOICE skin %s already speaks with skin %s\'s voice - nothing to change' % (D, r['char'] + r['voice']))
        if r.get('look'):
            src = next((row(r['char'], sk) for sk in (r.get('sources') or [r['skin']]) if row(r['char'], sk) and (row(r['char'], sk)['kawaii'] or row(r['char'], sk)['acc'] or row(r['char'], sk)['state'])), None)
            if src:
                n0 = len(edits); put(d['kawaii'], src['kawaii']); put(d['acc'], src['acc'])
                stt = src['state']
                def own_state(sk):                                           # the row's state animation data when it lives in that skin's own folder
                    st = (row(r['char'], sk) or {}).get('state')
                    return st if st and st[0] and (r['char'] + sk) in st[0] else None
                cands = _costumes(row, r['char'], r.get('sources') or [r['skin']])
                stt = next((own_state(c) for c in cands if own_state(c)), stt)
                def own_res(sk):                                             # the row's AbilityResTable (the animations / resources of the abilities) when it is that skin's own
                    rs = (row(r['char'], sk) or {}).get('res')
                    return rs if rs and rs[0] and (r['char'] + sk) in rs[0] else None
                res = next((own_res(c) for c in cands if own_res(c)), src['res'])
                if r.get('lookState', True): put(d['state'], stt)
                if r.get('lookState', True) and stt and stt[0]: log('VOICE state animations (walk, jump...) of skin %s: %s%s' % (D, stt[0].rsplit('/', 1)[-1].split('.')[0], '' if stt is src['state'] else ' (the costume\'s own data; the chosen skin\'s row points elsewhere)'))
                if len(edits) > n0: changed.append('hair/cloth collision, accessory sockets and state animations of skin %s' % r['skin'])
                if r.get('lookRes', True) and put(d['res'], res): changed.append('ability animations (%s)' % res[0].rsplit('/', 1)[-1].split('.')[0])
        if changed: log('VOICE skin %s now has the %s' % (D, ' and the '.join(changed))); done += 1
    if not done: return 0
    nu = bytearray(u)
    for st in sorted(edits, reverse=True):
        en, new = edits[st]; nu[st:en] = new
    nu = bytes(nu); delta = len(nu) - len(u); nb = bytearray(b)
    if delta:
        struct.pack_into('<q', nb, h['expoff'] + 28, ex[0]['size'] + delta); struct.pack_into('<q', nb, bulk_pos, hdr + len(nu) - 4)
    dp = os.path.join(out, 'Marvel/Content/Marvel/Data/DataTable/MarvelHeroSkinTable'); os.makedirs(os.path.dirname(dp), exist_ok=True)
    open(dp + '.uasset', 'wb').write(bytes(nb)); open(dp + '.uexp', 'wb').write(nu)
    return done

# ---------------------------------------------------------------- animation data files the game finds by the skin's id
_ANIM_ROOTS = (('Marvel', 'Content', 'Marvel', 'Characters'), GAS_ROOT)

def anim_data_files(vanilla, char, skin):
    """{key: path} of the data assets named after a skin's id: <skin>/AnimationDataAssets/* (walk / hit / aim sets), <skin>_AbilityResTable and the MarvelGAS plugin's
    <skin>_GAS_AbilityResTable. key = (root, name with the skin id written as '{S}'), so a costume's file finds the default's counterpart."""
    S = char + skin; out = {}
    for ri, root in enumerate(_ANIM_ROOTS):
        for dp, dn, fs in os.walk(os.path.join(vanilla, *root, char)):
            dn.sort()
            for f in sorted(fs):
                if not f.endswith('.uasset') or not os.path.exists(os.path.join(dp, f[:-7] + '.uexp')): continue
                p = os.path.join(dp, f); q = p.replace('\\', '/'); m = re.search(r'/%s/AnimationDataAssets/(.+)\.uasset$' % S, q)
                if m: out[(ri, 'AnimationDataAssets/' + m.group(1).replace(S, '{S}'))] = p
                elif f in (S + '_AbilityResTable.uasset', S + '_GAS_AbilityResTable.uasset'): out[(ri, f[:-7].replace(S, '{S}'))] = p
    return out

def build_anim_files(out, tdir, vanilla, records, log=print):
    """For a record with look + lookFiles: the default's animation data files (see anim_data_files) are written again with the content of the chosen skin's - or, when it has none of its own,
    its costume's (the skin its voice belongs to: Loki 004 -> 502), file by file: the chosen skin's own where it has one (506 has just a GAS table), else the costume's - under the default's names, so whatever the game finds by the default's id is the costume's. Anything these files point at
    (the animations themselves) stays where it is. A file the default has no counterpart of is skipped. Returns the number of records that got files."""
    js = os.path.join(tdir, 'MarvelHeroSkinTable.json'); recs = [r for r in records if r.get('look') and r.get('lookFiles')]
    if not recs or not vanilla: return 0
    if not os.path.exists(js): log('VOICE the game\'s hero skin table could not be read - animation data files left unchanged'); return 0
    spec = _voice_specs(json.load(open(js, encoding='utf8'))['exports'][0]); done = 0
    def row(c, sk): return spec.get(c + sk) or spec.get('ps' + c + sk)
    for r in recs:
        char = r['char']; T = char + r['target']; dflt = anim_data_files(vanilla, char, r['target'])
        if not dflt:
            log('VOICE skin %s has no animation data files in your folder - they could not be replaced (press Rescan in Skin Swap)' % T if r['target'] == '001' else 'VOICE skin %s has no animation data files of its own in the game (it uses the default skin\'s) - nothing to replace for it' % T)
            continue
        srcs = []
        for c in dict.fromkeys(_costumes(row, char, r.get('sources') or [r['skin']])):
            if c == r['target']: continue
            f = anim_data_files(vanilla, char, c)
            if f: srcs.append((c, f))
        if not srcs: log('VOICE skin %s: neither skin %s nor its costume has animation data files of its own in your folder - nothing replaced' % (T, char + r['skin'])); continue
        pick = {}                                                                                  # per file: the first skin that has it - the chosen skin's own (Loki 506: just its GAS table), else its costume's (502: the rest)
        for c, f in srcs:
            for key, pth in f.items(): pick.setdefault(key, (c, pth))
        wrote, skipped = {}, []
        for key in sorted(pick):
            C, sp = pick[key]; S = char + C; dp = dflt.get(key)
            if dp is None: skipped.append(os.path.basename(sp)[:-7].replace(S + '_', '')); continue
            try:
                dh = parse(dp)[1]; sh = parse(sp)[1]; opk, npk = sh['pkgname'], dh['pkgname']; ob, nb = os.path.basename(sp)[:-7], os.path.basename(dp)[:-7]
                def f(n, opk=opk, npk=npk, ob=ob, nb=nb):
                    if n == opk: return npk
                    if n in (ob, ob + '_C'): return nb + n[len(ob):]
                    return 'Default__' + nb + '_C' if n == 'Default__' + ob + '_C' else n
                data = rewrite_asset(sp, f, f)
                if data is None: skipped.append(ob.replace(S + '_', '')); continue
                dest = os.path.join(out, os.path.relpath(dp, vanilla)); os.makedirs(os.path.dirname(dest), exist_ok=True)
                open(dest, 'wb').write(data); shutil.copyfile(sp[:-7] + '.uexp', dest[:-7] + '.uexp'); wrote.setdefault(C, []).append(ob.replace(S + '_', ''))
            except Exception as e: skipped.append('%s (%s)' % (os.path.basename(sp)[:-7].replace(S + '_', ''), str(e)[:60]))
        if wrote:
            groups = [(c, wrote[c]) for c, _ in srcs if c in wrote]
            log('VOICE skin %s now has the animation data files of skin %s (%s)%s%s' % (T, char + groups[0][0], ', '.join(groups[0][1]), ''.join(' and of skin %s (%s)' % (char + c, ', '.join(w)) for c, w in groups[1:]),
                '; not in the default skin, left out: ' + ', '.join(skipped) if skipped else '')); done += 1
        else: log('VOICE skin %s: none of skin %s\'s animation data files could be written under the default\'s names (%s)' % (T, char + srcs[0][0], ', '.join(skipped) or 'none found'))
    return done

def _portrait_name(names, c):
    """The default skin's portrait texture of a hero as the table names it: img_heroportrait_<hero>0010_portrait for most, _small2 for a few (Hulk, Cloak & Dagger in the item table)."""
    cand = [n for n in names if re.fullmatch(r'img_heroportrait_%s0010_[A-Za-z0-9]+' % c, n)]
    return next((n for n in cand if n.endswith('_portrait')), cand[0] if cand else None)

def _variant(nm, i):
    """The same name with letter i upper-cased (i=0: unchanged). The game compares names without case, so every variant is the same picture, but the name table keeps them apart."""
    if not i: return nm
    return nm[:i - 1] + nm[i - 1].upper() + nm[i:] if i - 1 < len(nm) else nm

def build_hero_table(out, tdir, records, log=print):
    """Writes the game's UIHeroTable to `out`: the default skin's lobby portrait (hero gallery card, hero page, hero select portrait) is the texture
    img_heroportrait_<hero>0010_portrait; its two names in the table are re-pointed at the chosen skin's own half body picture img_skin_<hero><skin>.
    Nothing is copied: the game already ships that picture. The new names are shorter, so the file keeps its size. Returns the number of heroes changed."""
    uas = glob.glob(os.path.join(tdir, '**', 'UIHeroTable.uasset'), recursive=True)
    if not uas: log('PORTRAIT the game\'s hero table could not be read - lobby portrait left unchanged'); return 0
    ua = uas[0]; b, h = parse(ua); have = set(h['names']); mp = {}; done = 0
    for r in records:
        c = r['char']; old = _portrait_name(h['names'], c) or 'img_heroportrait_%s0010_portrait' % c
        # the game keeps it in .../OriginalSkin/ (older heroes) or .../OriginalSkin/2048/ (newer ones): take the path the table itself uses
        # the hero select / hero list card (HeroHeadBig, HeroListCard) uses img_selecthero_<hero>001: it is the same card art, so it follows too
        olds = [old, 'img_selecthero_%s001' % c]
        pk = {o: [n for n in h['names'] if n.startswith('/Game/') and n.endswith('/' + o)] for o in olds}; pkgs = [n for o in olds for n in pk[o]]
        if old not in have or not pkgs: log('PORTRAIT hero %s has no lobby portrait entry in the game\'s hero table - left unchanged' % c); continue
        pick = next((sk for sk in (r.get('sources') or [r['skin']]) if sk in (r.get('have') or [])), None)
        if not pick: log('PORTRAIT skin %s has no picture of its own (img_skin_%s) - lobby portrait left unchanged' % (c + r['skin'], c + r['skin'])); continue
        new = 'img_skin_%s%s' % (c, pick); done += 1
        # Several entries must end up as the same name. Two identical name-table entries would be merged and the references inside the table data would keep the old name,
        # so the second group gets the same name with a capital first letter: the game compares names without case, so both resolve to the same picture.
        # Newer heroes have TWO package paths for the same portrait (.../OriginalSkin/ and .../OriginalSkin/2048/), and the select-hero card has its own: every one of those
        # must end up as a DIFFERENT string (same spelling = merged by the name table, and the table data keeps pointing at the old name), so each gets its own letter-case variant.
        nxt = 0
        for k, o in enumerate(olds):
            if o in have: mp[o] = _variant(new, k)
            for opkg in pk[o]: mp[opkg] = '/Game/Marvel/UI/Textures/Show/Skin/' + _variant(new, nxt); nxt += 1
        log('PORTRAIT hero %s lobby portrait is now the picture of skin %s (%s)' % (c, pick, new))
    if not done: return 0
    nb = rewrite_asset(ua, lambda n: mp.get(n, n), lambda n: n)
    if nb is None: return 0
    dp = os.path.join(out, 'Marvel/Content/Marvel/Data/DataTable/HeroGallery/UIHeroTable'); os.makedirs(os.path.dirname(dp), exist_ok=True)
    open(dp + '.uasset', 'wb').write(nb); shutil.copyfile(os.path.splitext(ua)[0] + '.uexp', dp + '.uexp')
    return done

def build_item_table(out, tdir, records, log=print):
    """Writes the game's MarvelItemTable to `out`. The lobby's hero card shows the Poster of the EQUIPPED skin's item row (ItemSparseConfig.Poster). The default skin's row
    points at OriginalSkin/img_heroportrait_<hero>0010_portrait; here it is re-pointed at the chosen skin's own Poster (img_skin_<hero><skin>), whose names the table already has.
    Only the two name numbers of that one soft path are replaced in the table data: nothing in the file changes size. Returns the number of heroes changed."""
    uas = [f for f in glob.glob(os.path.join(tdir, '**', 'MarvelItemTable.uasset'), recursive=True)]
    if not uas: log('PORTRAIT the game\'s item table could not be read - lobby portrait left unchanged'); return 0
    ua = uas[0]; b, h = parse(ua); u = bytearray(open(os.path.splitext(ua)[0] + '.uexp', 'rb').read()); names = h['names']; idx = {}
    for i, n in enumerate(names): idx.setdefault(n, i)
    done = 0; renames = {}
    log('PORTRAIT item table: %d names, %d of them img_skin pictures' % (len(names), sum(1 for n in names if 'img_skin_' in n)))
    for r in records:
        c = r['char']; old = _portrait_name(names, c) or 'img_heroportrait_%s0010_portrait' % c
        opk = [n for n in names if n.startswith('/Game/') and n.endswith('/' + old)]
        if not opk or old not in idx: log('PORTRAIT hero %s has no default portrait in the game\'s item table - left unchanged' % c); continue
        pkg_of = lambda n: '/Game/Marvel/UI/Textures/Show/Skin/' + n
        cand = [sk for sk in (r.get('sources') or [r['skin']]) if sk in (r.get('have') or [sk])]
        pick = next((sk for sk in cand if 'img_skin_%s%s' % (c, sk) in idx and pkg_of('img_skin_%s%s' % (c, sk)) in idx), None)
        hits = []
        for op in opk:                                 # the Poster points at one of the portrait's package paths (more than one exists for newer heroes)
            pat = struct.pack('<iiii', idx[op], 0, idx[old], 0); hh = [m for m in range(len(u) - 15) if u[m:m + 16] == pat]
            if len(hh) == 1: hits = hh; opk = [op]; break
        if len(hits) != 1: log('PORTRAIT the default portrait of hero %s was found %d times in the item table (expected once) - left unchanged' % (c, len(hits))); continue
        if pick:                                       # the table already knows that picture's names: only the two name numbers of the Poster change
            new = 'img_skin_%s%s' % (c, pick); u[hits[0]:hits[0] + 16] = struct.pack('<iiii', idx[pkg_of(new)], 0, idx[new], 0)
        else:                                          # not in the table's name list: rename the default portrait's two names instead (shorter, so the file keeps its size)
            pick = cand[0] if cand else None
            if not pick: log('PORTRAIT skin %s has no picture of its own - lobby portrait left unchanged' % (c + r['skin'])); continue
            new = 'img_skin_%s%s' % (c, pick); renames[opk[0]] = pkg_of(new); renames[old] = new
            log('PORTRAIT (names of %s are not in the item table; renaming the default portrait entry)' % new)
        done += 1
        log('PORTRAIT hero %s: the default skin\'s lobby portrait is now the picture of skin %s (%s)' % (c, pick, new))
    if not done: return 0
    dp = os.path.join(out, 'Marvel/Content/Marvel/Data/DataTable/MarvelItemTable'); os.makedirs(os.path.dirname(dp), exist_ok=True)
    if renames: open(dp + '.uasset', 'wb').write(rewrite_asset(ua, lambda n: renames.get(n, n), lambda n: n))
    else: shutil.copyfile(ua, dp + '.uasset')
    open(dp + '.uexp', 'wb').write(bytes(u))
    return done

def swap_mvp_table(out, mvp_dir, char, new_skin, target, log=print, sources=None):
    return 1 if build_mvp_table(out, mvp_dir, [dict(char=char, skin=new_skin, target=target, sources=sources)], log) else 0

# ---------------------------------------------------------------- consistency check of a built mod
def check_output(root, char, log=print, tgt='001'):
    files = {}
    for p in glob.glob(os.path.join(root, '**', '*.uasset'), recursive=True):
        b, h = parse(p); files[h['pkgname']] = (b, h, exports(b, h), imports_full(b, h))
    bad = []
    for pkg, (b, h, ex, im) in files.items():
        if not pkg.startswith(('/Game/', '/MarvelGAS/')) or not pkg.endswith(os.path.basename(pkg)): bad.append('odd package name ' + pkg)
    paths = {}
    for pkg, (b, h, ex, im) in files.items():
        s = set()
        for e in ex:
            p = [nm(h, e['name'])]; o = e['outer']
            while o > 0: p.append(nm(h, ex[o - 1]['name'])); o = ex[o - 1]['outer']
            s.add('/'.join(reversed(p)))
        paths[pkg] = s
    checked = 0; hashed = 0
    for pkg, (b, h, ex, im) in files.items():
        for i, imp in enumerate(im):
            if imp['outer'] == 0: continue
            chain = [nm(h, imp['on'])]; o = imp
            while o['outer'] < 0: o = im[-o['outer'] - 1]; chain.append(nm(h, o['on']))
            if chain[-1] in files:
                if chain[0].startswith('__zenrawexporthash'): hashed += 1; continue     # zen imports by raw export hash: not resolvable by name (the game's own files have them too)
                checked += 1
                if '/'.join(reversed(chain[:-1])) not in paths[chain[-1]]: bad.append('%s -> %s : %s' % (pkg.split('/')[-1], chain[-1].split('/')[-1], chain[0]))
    D = '/Game/Marvel/Characters/%s/%s%s/%s%s_' % (char, char, tgt, char, tgt)
    need = {nm(h, imp['on']) for pkg, (b, h, ex, im) in files.items() for imp in im if imp['outer'] == 0 and re.search(r'/%s\d{3}_(?:\d{5}_)?(Child|Show|Like)(BP|BQ|Actor_BP|Actor_BQ)(_[A-Z][a-z]+)?$' % char, nm(h, imp['on']))}
    miss = sorted(p.split('/')[-1] for p in need if p not in files and p.startswith('/Game/Marvel/Characters/%s/%s001/' % (char, char))) if tgt == '001' else []   # (another skin: its parent is the untouched vanilla default)
    def parent(pkg):
        b, h, ex, im = files[pkg]
        for e in ex:
            n = nm(h, e['name'])
            if n.endswith('_C') and not n.startswith('Default__') and e['sup'] < 0:
                o = im[-e['sup'] - 1]; sup = nm(h, o['on'])
                while o['outer'] < 0: o = im[-o['outer'] - 1]
                return nm(h, o['on']), sup
        return None, None
    dpk = sorted(p for p in files if re.match(r'^%s(?:\d{5}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?$' % re.escape(D), p))
    for k in KINDS:
        if not any(p[len(D):].startswith(k) for p in dpk): log('chain %-5s default %s Blueprint not in the mod (vanilla file is used)' % (k, k))
    for pk in dpk:
        k = pk[len(D):]; chain = []; cur = pk
        while cur in files and cur not in chain: chain.append(cur); cur, _ = parent(cur)
        cyc = cur in chain
        log('chain %-16s %s%s' % (k, ' -> '.join(c.split('/')[-1] for c in chain), ' -> ' + (cur.split('/')[-1] if cur else '?') + (' !!CYCLE' if cyc else '')))
        if cyc: bad.append('cycle in ' + k)
    stale = [pkg.split('/')[-1] for pkg, (b, h, ex, im) in files.items() if not re.search(r'%s001_(?:\d{5}_)?(Child|Show|Like)(BP|BQ|Actor_BP|Actor_BQ)(_[A-Z][a-z]+)?$' % char, pkg) and any(re.match(r'^%s(?:\d{5}_)?(Child|Show|Like)(BP|Actor_BP)(_[A-Z][a-z]+)?$' % re.escape(D), nm(h, i['on'])) for i in im if i['outer'] == 0)] if tgt == '001' else []
    log('check: %d files, %d cross-references into the mod resolved%s%s' % (len(files), checked, (' (%d by raw export hash, checked by rivals-cli instead)' % hashed) if hashed else '', ', PROBLEMS: ' + '; '.join(bad[:5]) if bad else ' - no problems'))
    if miss: log('!!  referenced but missing from the mod: %s' % ', '.join(miss)); bad.append('missing BQ')
    if stale: log('!!  still point at the replaced default (they would inherit the swap): %s' % ', '.join(stale)); bad.append('stale')
    return not bad

def nm(h, t): return fn(h, t[0]) + ('_%d' % (t[1] - 1) if t[1] else '')

def imports_full(b, h):
    r = R(b, h['impoff']); out = []
    for _ in range(h['impcnt']):
        r.i32(); r.i32(); r.i32(); r.i32(); outer = r.i32(); on = (r.i32(), r.i32()); r.i32()
        out.append(dict(outer=outer, on=on))
    return out

# ---------------------------------------------------------------- main
def find(root, name):
    for dp, _, fs in os.walk(root):
        if name in fs: return os.path.join(dp, name)
    sys.exit('vanilla file not found: ' + name)

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--template', help='working swap mod of the same hero (omit for --from-scratch mode)'); ap.add_argument('--vanilla', required=True)
    ap.add_argument('--ids', help='MarvelRivalsCharacterIDs.md or hero_id.txt - used to report skins whose Blueprints are missing (scratch mode)')
    ap.add_argument('--char', default='1048'); ap.add_argument('--old-skin')
    ap.add_argument('--new-skin'); ap.add_argument('--out')
    ap.add_argument('--sfx-skin', help='take the sounds from this skin (3 digits, e.g. 302) instead of the new skin; "default" keeps the default skin\'s own sounds')
    ap.add_argument('--replace', default='child,show,like', help='which default Blueprints to replace with the new skin\'s: any of child,show,like or none (for testing which part crashes; the BQ copies and re-pointed skins are always built)')
    ap.add_argument('--scan', action='store_true', help='describe what is in --vanilla (heroes, skins, missing skins) and exit')
    ap.add_argument('--list-sfx', action='store_true', help='list the skins whose sound tables are in --vanilla (needs --char) and exit')
    ap.add_argument('--new-sfx-skin'); ap.add_argument('--old-sfx-skin'); ap.add_argument('--no-sfx', action='store_true', help=argparse.SUPPRESS)
    ap.add_argument('--keep-template-sfx', action='store_true', help="keep the template mod's sounds (don't retag montages)")
    a = ap.parse_args()
    if a.scan:
        info = analyze_folder(a.vanilla, a.ids)
        for c, h in info['heroes'].items():
            print('hero %s %s: complete skins %s | tables %s%s%s' % (c, h['name'], ','.join(h['full']), ','.join(h['tables']) or '-', ' | MISSING ' + ','.join(h['missing']) if h['missing'] else '', ' | NOT IN LIST ' + ','.join(h['unlisted']) if h['unlisted'] else ''))
        return
    if a.list_sfx: list_sfx(a); return
    if not a.new_skin or not a.out: sys.exit('--new-skin and --out are required')
    if os.path.exists(a.out): sys.exit('output exists: ' + a.out)
    if not a.template:                                   # ---- from-scratch mode: no working mod needed
        ok = scratch_build(a)
        print('done ->', a.out, '' if ok else '  (see the !! lines above)'); return
    if not a.old_skin: sys.exit('--old-skin is required in template mode')
    if a.sfx_skin and not a.new_sfx_skin: a.new_sfx_skin = a.sfx_skin       # template mode: same option, montage skin tag
    if a.char != '1048': print('note: montage SFX skin tags were verified on Psylocke (1048) only')
    shutil.copytree(a.template, a.out)
    d = glob.glob(os.path.join(a.out, '**', a.char + '001'), recursive=True)[0]
    for k in ('Child', 'Like', 'Show'):
        src = find(a.vanilla, '%s%s_%sBP.uasset' % (a.char, a.new_skin, k))
        open(os.path.join(d, '%s001_%sBP.uasset' % (a.char, k)), 'wb').write(make_default_bp(src, a.new_skin))
        shutil.copyfile(src[:-7] + '.uexp', os.path.join(d, '%s001_%sBP.uexp' % (a.char, k)))
        print('BP  %sBP <- vanilla %s' % (k, a.new_skin))
    if a.keep_template_sfx or a.no_sfx:
        print("SFX  kept from template (montages in %s001/Animations left untouched)" % a.char)
    else:
        retag_montages(os.path.join(d, 'Animations'), int(a.old_sfx_skin or a.old_skin), int(a.new_sfx_skin or a.new_skin), print)
    print('done ->', a.out)

if __name__ == '__main__': main()
