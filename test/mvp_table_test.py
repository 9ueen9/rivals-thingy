import os, sys, json, struct, shutil, tempfile, random
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(HERE, '..', 'engine'))
import mrswap as M

def fs(s): e = s.encode('latin1') + b'\0'; return struct.pack('<i', len(e)) + e
rnd = random.Random(3)
def entry(item, lobby, dark):
    """property header (3 bytes when something is zero - ShowDarkBg false -, else 2) + the fields; every field's bytes are random so a wrong copy is seen"""
    header = bytes([0x11, 0x22, 0x33]) if not dark else bytes([0x44, 0x55])
    ls, lv = bytes(rnd.randrange(256) for _ in range(20)), bytes(rnd.randrange(256) for _ in range(20))
    parts = [('SkinItemID', fs(item), 'str', item), ('LevelSequencePlayStyle', ls, 'soft_object', 'ls'), ('LobbyID', fs(lobby), 'str', lobby), ('Level', lv, 'soft_object', 'lv'),
             ('HeroShapeID', struct.pack('<i', -1), 'int', -1), ('MVPActorClass', b'\x07' * 20, 'soft_object', '')] + [('ShowDarkBg', b'\x01' if dark else b'', 'bool', bool(dark))]
    return header, parts

work = tempfile.mkdtemp(); mvp = os.path.join(work, 'mvp'); os.makedirs(mvp)
shutil.copy(os.path.join(HERE, 'fixtures/table/stub.uasset'), os.path.join(mvp, 'UIHeroMVPTable.uasset'))
u = bytearray(open(os.path.join(HERE, 'fixtures/table/stub.uexp'), 'rb').read())
b, h = M.parse(os.path.join(mvp, 'UIHeroMVPTable.uasset')); hdr = h['hdrsize']
def place(pos, item, lobby, dark):
    header, parts = entry(item, lobby, dark); u[pos - 4:pos] = struct.pack('<i', 1); o = pos; u[o:o + len(header)] = header; o += len(header); fields = []
    for name, raw, kind, val in parts:
        u[o:o + len(raw)] = raw; v = {'kind': kind}; v['path' if kind == 'soft_object' else 'value'] = val
        fields.append({'name': name, 'value': v, 'span': [hdr + o, hdr + o + len(raw)]}); o += len(raw)
    return fields, (hdr + pos - 4, hdr + o), bytes(u[pos:o])
def row(name, fl, sp): return {'name': name, 'fields': [{'name': 'SkinBindList', 'value': {'kind': 'array', 'items': [{'kind': 'struct', 'name': 'UIHeroMVPBind', 'fields': fl}]}, 'span': list(sp)}]}
f1, sp1, raw1 = place(104, '1011001', '00_mvp', 0)       # default of hero 1011 (3 byte header)
f2, sp2, raw2 = place(404, '1011304', 'mvp_1011304309', 1)  # special scene of skin 304 (2 byte header, longer lobby id)
f3, sp3, raw3 = place(704, 'ps1011305', 'mvp_1011301306', 0)
f4, sp4, raw4 = place(1004, '1012001', '00_mvp', 0)      # default of hero 1012
f5, sp5, raw5 = place(1304, '1012400', 'mvp_1012400305', 0)
doc = {'exports': [{'serial_offset': hdr, 'serial_size': len(u) - 4, 'data_table': {'rows': [row('1011001301', f1, sp1), row('1011304309', f2, sp2), row('1011301306', f3, sp3), row('1012001301', f4, sp4), row('1012400305', f5, sp5)]}}]}
open(os.path.join(mvp, 'UIHeroMVPTable.json'), 'w').write(json.dumps(doc)); open(os.path.join(mvp, 'UIHeroMVPTable.uexp'), 'wb').write(bytes(u))
out = os.path.join(work, 'out'); logs = []
rel = 'Marvel/Content/Marvel/Data/DataTable/UI/HeroSkin/UIHeroMVPTable'
assert M.build_mvp_table(out, mvp, [dict(char='1011', skin='304', target='001')], logs.append) == 1, logs
nu = open(os.path.join(out, rel + '.uexp'), 'rb').read()
new1 = raw2[:2] + fs('1011001') + raw2[2 + len(fs('1011304')):]       # the source's own header, the default's id, the source's settings
assert nu[104:104 + len(new1)] == new1 and len(nu) == len(u) - len(raw1) + len(new1) and nu[-4:] == bytes(u[-4:])
assert nu[104 + len(new1):] == bytes(u[104 + len(raw1):]), 'everything after the entry is unchanged'
b2, h2 = M.parse(os.path.join(out, rel + '.uasset')); e2 = M.exports(b2, h2)
assert e2[0]['size'] == len(nu) - 4 and struct.unpack_from('<q', b2, h2['tail'] + 76)[0] == h2['hdrsize'] + len(nu) - 4
print(logs[-1])
# two heroes in one table (edits from the end of the file backwards)
out2 = os.path.join(work, 'out2'); logs = []
assert M.build_mvp_table(out2, mvp, [dict(char='1011', skin='304', target='001'), dict(char='1012', skin='400', target='001')], logs.append) == 2, logs
nu2 = open(os.path.join(out2, rel + '.uexp'), 'rb').read(); new4 = raw5[:3] + fs('1012001') + raw5[3 + len(fs('1012400')):]
assert nu2.count(new1) == 1 and nu2.count(new4) == 1 and len(nu2) == len(u) - len(raw1) + len(new1) - len(raw4) + len(new4)
# a recolor without an entry plays its parent's: found through the chain; nothing found: unchanged
logs = []; assert M.build_mvp_table(tempfile.mkdtemp(), mvp, [dict(char='1011', skin='399', target='001')], logs.append) == 0 and 'no MVP entry' in logs[-1], logs
logs = []; assert M.build_mvp_table(tempfile.mkdtemp(), mvp, [dict(char='1011', skin='399', target='001', sources=['399', '305'])], logs.append) == 1, logs
# a table that does not match its dump is refused
open(os.path.join(mvp, 'UIHeroMVPTable.uexp'), 'wb').write(bytes(u[:-10]))
logs = []; assert M.build_mvp_table(tempfile.mkdtemp(), mvp, [dict(char='1011', skin='304', target='001')], logs.append) == 0 and 'does not match' in logs[-1], logs
# a hero with two entries in the SAME row (e.g. Phoenix) must not trip the sort (dicts are not comparable)
ents = [('1011304309', {'SkinItemID': {'value': {'value': '1011304'}}}), ('1011304309', {'SkinItemID': {'value': {'value': '1011304'}}})]
assert M.mvp_table_pick(ents, '1011', '304', True)[0] == '1011304309'
print('mvp table ok')
