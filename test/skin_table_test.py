import os, sys, json, struct, shutil, tempfile, random
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(HERE, '..', 'engine'))
import mrswap as M
rnd = random.Random(7)
def fs(s): e = s.encode('latin1') + b'\0'; return struct.pack('<i', len(e)) + e
work = tempfile.mkdtemp(); d = os.path.join(work, 't'); os.makedirs(d)
shutil.copy(os.path.join(HERE, 'fixtures/table/stub.uasset'), os.path.join(d, 'UISkinTable.uasset'))
u = bytearray(open(os.path.join(HERE, 'fixtures/table/stub.uexp'), 'rb').read())
b, h = M.parse(os.path.join(d, 'UISkinTable.uasset')); hdr = h['hdrsize']
pos = 50; rows = []; parts = {}
for name, item, lobby in [('10110010', '1011001', '00_skin'), ('10115060', '1011506', 'skin_1011506'), ('10113040', '1011304', 'skin_1011304'), ('10115050', '1011505', '00_skin')]:
    pos += 8; start = pos                                  # row name + header (not interesting here)
    parts[name] = (fs(item), fs(lobby), bytes(rnd.randrange(256) for _ in range(20)), bytes(rnd.randrange(256) for _ in range(30)))
    f = []
    for k, raw in zip(['SkinItemID', 'LobbyID', 'SkinLevel', 'ShowActorClass'], parts[name]):
        v = {'kind': 'str', 'value': item} if k == 'SkinItemID' else {'kind': 'str', 'value': lobby} if k == 'LobbyID' else {'kind': 'soft_object', 'path': 'p/' + name}
        u[pos:pos + len(raw)] = raw; f.append({'name': k, 'value': v, 'span': [hdr + pos, hdr + pos + len(raw)]}); pos += len(raw)
    rows.append({'name': name, 'fields': f})
doc = {'names': [], 'exports': [{'serial_offset': hdr, 'serial_size': len(u) - 4, 'data_table': {'rows': rows}}]}
json.dump(doc, open(os.path.join(d, 'UISkinTable.json'), 'w')); open(os.path.join(d, 'UISkinTable.uexp'), 'wb').write(bytes(u))
rel = 'Marvel/Content/Marvel/Data/DataTable/HeroGallery/UISkinTable'; logs = []
assert M.build_skin_table(os.path.join(work, 'o'), d, [dict(char='1011', skin='506', target='001')], logs.append) == 1, logs
nu = open(os.path.join(work, 'o', rel + '.uexp'), 'rb').read()
p0 = parts['10110010']; p1 = parts['10115060']; s0 = u.index(p0[1])
assert nu[s0:s0 + len(p1[1]) + 20] == p1[1] + p1[2] and nu[s0 + len(p1[1]) + 20:s0 + len(p1[1]) + 50] == p0[3], 'LobbyID+SkinLevel copied, ShowActorClass kept'
assert len(nu) == len(u) + len(p1[1]) - len(p0[1])
b2, h2 = M.parse(os.path.join(work, 'o', rel + '.uasset')); e2 = M.exports(b2, h2)
assert e2[0]['size'] == len(nu) - 4 and struct.unpack_from('<q', b2, h2['tail'] + 76)[0] == h2['hdrsize'] + len(nu) - 4
logs = []; assert M.build_skin_table(os.path.join(work, 'o2'), d, [dict(char='1011', skin='505', target='001', sources=['505', '304'])], logs.append) == 1 and 'skin 304' in logs[-1], logs   # 505 has 00_skin: parent's
logs = []; assert M.build_skin_table(os.path.join(work, 'o3'), d, [dict(char='1011', skin='505', target='001')], logs.append) == 0 and 'no costume-page' in logs[-1], logs
print('skin table ok')
