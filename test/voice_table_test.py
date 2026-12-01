import os, sys, json, struct, shutil, tempfile, random
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(HERE, '..', 'engine'))
import mrswap as M
rnd = random.Random(11)
work = tempfile.mkdtemp(); d = os.path.join(work, 't'); os.makedirs(d)
shutil.copy(os.path.join(HERE, 'fixtures/table/stub.uasset'), os.path.join(d, 'MarvelHeroSkinTable.uasset'))
u = bytearray(open(os.path.join(HERE, 'fixtures/table/stub.uexp'), 'rb').read())
b, h = M.parse(os.path.join(d, 'MarvelHeroSkinTable.uasset')); hdr = h['hdrsize']
pos = 40; raw = {}
def soft(path):
    global pos
    r = bytes(rnd.randrange(256) for _ in range(20)); u[pos:pos + 20] = r; sp = [hdr + pos, hdr + pos + 20]; pos += 20; raw.setdefault(path, r)
    return {'value': {'kind': 'soft_object', 'path': path}, 'span': sp}
def skin(item, voice):
    global pos
    sid = {'name': 'SkinItemID', 'value': {'kind': 'str', 'value': item}, 'span': [0, 0]}
    vt = dict(soft('/G/%s_HeroVoice.%s_HeroVoice' % (voice, voice)), name='VoiceTable')
    vi = dict(soft('/G/%s_VoiceItem.x' % voice + ('' if voice == '1016502' else item)), name='VoiceItem'); br = dict(soft('/G/%s_BreathItem.x' % voice + ('' if voice == '1016502' else item)), name='BreathItem')
    sc = {'name': 'SculptSpecs', 'value': {'kind': 'array', 'items': [{'kind': 'struct', 'name': 'S', 'fields': [vi, br]}]}, 'span': [0, 0]}
    return {'kind': 'struct', 'name': 'Spec', 'fields': [sid, vt, sc]}
specs = [skin('1016001', '1016001'), skin('1016502', '1016502'), skin('1016504', '1016502')]
row = {'name': '1016', 'fields': [{'name': 'SkinSpecs', 'value': {'kind': 'array', 'items': specs}, 'span': [0, 0]}]}
json.dump({'names': [], 'exports': [{'serial_offset': hdr, 'serial_size': len(u) - 4, 'data_table': {'rows': [row]}}]}, open(os.path.join(d, 'MarvelHeroSkinTable.json'), 'w'))
open(os.path.join(d, 'MarvelHeroSkinTable.uexp'), 'wb').write(bytes(u))
rel = 'Marvel/Content/Marvel/Data/DataTable/MarvelHeroSkinTable'; logs = []
assert M.build_voice_table(os.path.join(work, 'o'), d, [dict(char='1016', skin='502', voice='502', target='001')], logs.append) == 1, logs
nu = open(os.path.join(work, 'o', rel + '.uexp'), 'rb').read(); assert len(nu) == len(u)
f = lambda spec, i: bytes(nu[specs[spec]['fields'][i]['value']['span'][0] - hdr:][:20]) if False else None
def at(sp): return bytes(nu[sp[0] - hdr:sp[1] - hdr])
d0, s1 = specs[0], specs[1]
assert at(d0['fields'][1]['span'] if 'span' in d0['fields'][1] else d0['fields'][1]['span']) == at(s1['fields'][1]['span'])
it0, it1 = d0['fields'][2]['value']['items'][0]['fields'], s1['fields'][2]['value']['items'][0]['fields']
assert at(it0[0]['span']) == at(it1[0]['span']) and at(it0[1]['span']) == at(it1[1]['span'])
assert at(specs[2]['fields'][1]['span']) == bytes(u[specs[2]['fields'][1]['span'][0] - hdr:][:20]), 'other skins untouched'
logs = []; assert M.build_voice_table(os.path.join(work, 'o2'), d, [dict(char='1016', skin='504', voice='504', target='502')], logs.append) == 0 and 'already speaks' in logs[-1], logs
logs = []; assert M.build_voice_table(os.path.join(work, 'o3'), d, [dict(char='1016', skin='999', voice='999', target='001')], logs.append) == 0, logs
# look: KawaiiCollisionAssetInBattle (same size) + AccessorySocketConfig (different size) copied from the chosen skin's row
d2 = os.path.join(work, 't2'); os.makedirs(d2); shutil.copy(os.path.join(d, 'MarvelHeroSkinTable.uasset'), d2)
u2 = bytearray(open(os.path.join(HERE, 'fixtures/table/stub.uexp'), 'rb').read()); pos = 40; rnd2 = random.Random(5)
def blob(n):
    global pos
    r = bytes(rnd2.randrange(256) for _ in range(n)); u2[pos:pos + n] = r; sp = [hdr + pos, hdr + pos + n]; pos += n; return r, sp
def spec2(item, kn, an):
    kw, ksp = blob(20); ac, asp = blob(an)
    return ({'kind': 'struct', 'name': 'Spec', 'fields': [
        {'name': 'SkinItemID', 'value': {'kind': 'str', 'value': item}, 'span': [0, 0]},
        {'name': 'VoiceTable', 'value': {'kind': 'soft_object', 'path': 'v'}, 'span': [hdr + 3, hdr + 23]},
        {'name': 'AccessorySocketConfig', 'value': {'kind': 'map', 'entries': []}, 'span': asp},
        {'name': 'SculptSpecs', 'value': {'kind': 'array', 'items': [{'kind': 'struct', 'name': 'S', 'fields': [{'name': 'KawaiiCollisionAssetInBattle', 'value': {'kind': 'soft_object', 'path': 'k' + item}, 'span': ksp}]}]}, 'span': [0, 0]}]}, kw, ac)
(sd0, kd0, ad0), (sd1, kd1, ad1) = spec2('1020001', 0, 30), spec2('1020302', 0, 70)
row2 = {'name': '1020', 'fields': [{'name': 'SkinSpecs', 'value': {'kind': 'array', 'items': [sd0, sd1]}, 'span': [0, 0]}]}
json.dump({'names': [], 'exports': [{'serial_offset': hdr, 'serial_size': len(u2) - 4, 'data_table': {'rows': [row2]}}]}, open(os.path.join(d2, 'MarvelHeroSkinTable.json'), 'w'))
open(os.path.join(d2, 'MarvelHeroSkinTable.uexp'), 'wb').write(bytes(u2))
logs = []; assert M.build_voice_table(os.path.join(work, 'o4'), d2, [dict(char='1020', skin='302', target='001', look=True)], logs.append) == 1, logs
nu = open(os.path.join(work, 'o4', rel + '.uexp'), 'rb').read(); assert len(nu) == len(u2) + 40, (len(nu), len(u2))
assert kd1 in nu and ad1 in nu and kd0 not in nu and ad0 not in nu, 'collision asset + sockets of 302 are in, the default\'s are out'
b4, h4 = M.parse(os.path.join(work, 'o4', rel + '.uasset')); e4 = M.exports(b4, h4)
assert e4[0]['size'] == len(nu) - 4 and struct.unpack_from('<q', b4, h4['tail'] + 76)[0] == h4['hdrsize'] + len(nu) - 4
logs = []; assert M.build_voice_table(os.path.join(work, 'o5'), d2, [dict(char='1020', skin='302', target='001')], logs.append) == 0
print('voice table ok')
