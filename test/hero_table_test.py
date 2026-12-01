import os, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(HERE, '..', 'engine')); sys.path.insert(0, HERE)
import mrswap as M, synth
work = tempfile.mkdtemp(); d = os.path.join(work, 't'); os.makedirs(d)
OP = '/Game/Marvel/UI/Textures/Show/Skin/OriginalSkin/'
names = ['/Game/Marvel/Data/DataTable/HeroGallery/UIHeroTable', 'UIHeroTable', OP + 'img_heroportrait_10480010_portrait', 'img_heroportrait_10480010_portrait',
         OP + 'img_heroportrait_10110010_portrait', 'img_heroportrait_10110010_portrait', OP + '2048/img_heroportrait_10570010_portrait', OP + 'img_heroportrait_10570010_portrait', 'img_heroportrait_10570010_portrait', '/Game/Marvel/UI/Textures/HeroPortrait/SelectHero/img_selecthero_1057001', 'img_selecthero_1057001', OP + 'img_heroportrait_10250010_small2', 'img_heroportrait_10250010_small2', '/Script/Engine', 'DataTable', '/Game/Marvel/UI/Textures/HeroPortrait/SelectHero/img_selecthero_1048001', 'img_selecthero_1048001']
ua = synth.build_uasset(names[0], names, [], [dict(cls=0, name=1)], namesref=2)
open(os.path.join(d, 'UIHeroTable.uasset'), 'wb').write(ua); open(os.path.join(d, 'UIHeroTable.uexp'), 'wb').write(b'UEXP' + b'\0' * 64)
rel = 'Marvel/Content/Marvel/Data/DataTable/HeroGallery/UIHeroTable'; logs = []
assert M.build_hero_table(os.path.join(work, 'o'), d, [dict(char='1048', skin='306', target='001', have=['306'])], logs.append) == 1, logs
b, h = M.parse(os.path.join(work, 'o', rel + '.uasset'))
assert len(b) == len(ua) and h['hdrsize'] == M.parse(os.path.join(d, 'UIHeroTable.uasset'))[1]['hdrsize']
assert 'img_skin_1048306' in h['names'] and '/Game/Marvel/UI/Textures/Show/Skin/img_skin_1048306' in h['names']
assert not any('10480010' in n or 'selecthero_1048001' in n for n in h['names']), h['names']; assert 'Img_skin_1048306' in h['names'] and len(h['names']) == len(M.parse(os.path.join(d, 'UIHeroTable.uasset'))[1]['names']), 'no merged or parked names'; assert any('10110010' in n for n in h['names']), 'only that hero changes'
assert open(os.path.join(work, 'o', rel + '.uexp'), 'rb').read() == b'UEXP' + b'\0' * 64
logs = []; assert M.build_hero_table(os.path.join(work, 'o2'), d, [dict(char='1048', skin='399', target='001', have=['306'])], logs.append) == 0 and 'no picture' in logs[-1], logs
logs = []; assert M.build_hero_table(os.path.join(work, 'o3'), d, [dict(char='1048', skin='399', target='001', sources=['399', '306'], have=['306'])], logs.append) == 1, logs
logs = []; assert M.build_hero_table(os.path.join(work, 'o4'), d, [dict(char='1099', skin='306', have=['306'])], logs.append) == 0 and 'no lobby portrait' in logs[-1], logs
logs = []; assert M.build_hero_table(os.path.join(work, 'o5'), d, [dict(char='1057', skin='502', have=['502'])], logs.append) == 1, logs
b5, h5 = M.parse(os.path.join(work, 'o5', rel + '.uasset')); assert '/Game/Marvel/UI/Textures/Show/Skin/img_skin_1057502' in h5['names'] and not any('10570010' in n for n in h5['names'])
SP = '/Game/Marvel/UI/Textures/Show/Skin/'
assert all(x in h5['names'] for x in (SP + 'img_skin_1057502', SP + 'Img_skin_1057502', SP + 'iMg_skin_1057502')) and not any('selecthero_1057001' in n for n in h5['names']), h5['names']
assert len(h5['names']) == len(M.parse(os.path.join(d, 'UIHeroTable.uasset'))[1]['names']), 'the three package paths of a newer hero must not merge'
# Cloak & Dagger's default portrait is called _small2, not _portrait
logs = []; assert M.build_hero_table(os.path.join(work, 'o6'), d, [dict(char='1025', skin='004', have=['004'])], logs.append) == 1, logs
b6, h6 = M.parse(os.path.join(work, 'o6', rel + '.uasset')); assert 'img_skin_1025004' in h6['names'] and not any('10250010' in n for n in h6['names']), h6['names']
# item table: the default skin's Poster (a pair of name numbers in the data) is re-pointed at an existing img_skin name pair, nothing else changes
import struct
inames = ['/Game/Marvel/Data/DataTable/MarvelItemTable', 'MarvelItemTable', OP + 'img_heroportrait_10480010_portrait', 'img_heroportrait_10480010_portrait',
          '/Game/Marvel/UI/Textures/Show/Skin/img_skin_1048306', 'img_skin_1048306', '/Script/Engine', 'DataTable']
ti = os.path.join(work, 'ti'); os.makedirs(ti)
open(os.path.join(ti, 'MarvelItemTable.uasset'), 'wb').write(synth.build_uasset(inames[0], inames, [], [dict(cls=0, name=1)], namesref=len(inames)))
ux = b'\x01' * 12 + struct.pack('<iiiii', 2, 0, 3, 0, 0) + b'\x02' * 12 + b'TAIL'; open(os.path.join(ti, 'MarvelItemTable.uexp'), 'wb').write(ux)
logs = []; assert M.build_item_table(os.path.join(work, 'oi'), ti, [dict(char='1048', skin='306')], logs.append) == 1, logs
nu = open(os.path.join(work, 'oi', 'Marvel/Content/Marvel/Data/DataTable/MarvelItemTable.uexp'), 'rb').read()
assert len(nu) == len(ux) and nu[12:32] == struct.pack('<iiiii', 4, 0, 5, 0, 0) and nu[:12] == ux[:12] and nu[32:] == ux[32:]
logs = []; assert M.build_item_table(os.path.join(work, 'oi2'), ti, [dict(char='1048', skin='399', have=['399'])], logs.append) == 1 and any('renaming' in l for l in logs), logs
bi, hi = M.parse(os.path.join(work, 'oi2', 'Marvel/Content/Marvel/Data/DataTable/MarvelItemTable.uasset')); assert 'img_skin_1048399' in hi['names'] and not any('10480010' in n for n in hi['names'])
# item table, Cloak & Dagger: _small2 default portrait, and the skin picture names already in the table
inames2 = ['/Game/Marvel/Data/DataTable/MarvelItemTable', 'MarvelItemTable', OP + 'img_heroportrait_10250010_small2', 'img_heroportrait_10250010_small2',
           '/Game/Marvel/UI/Textures/Show/Skin/img_skin_1025004', 'img_skin_1025004', '/Script/Engine', 'DataTable']
t2 = os.path.join(work, 'ti2'); os.makedirs(t2)
open(os.path.join(t2, 'MarvelItemTable.uasset'), 'wb').write(synth.build_uasset(inames2[0], inames2, [], [dict(cls=0, name=1)], namesref=len(inames2)))
open(os.path.join(t2, 'MarvelItemTable.uexp'), 'wb').write(ux)
logs = []; assert M.build_item_table(os.path.join(work, 'oi3'), t2, [dict(char='1025', skin='004')], logs.append) == 1, logs
assert open(os.path.join(work, 'oi3', 'Marvel/Content/Marvel/Data/DataTable/MarvelItemTable.uexp'), 'rb').read()[12:32] == struct.pack('<iiiii', 4, 0, 5, 0, 0)
print('hero table ok')
