"""Bridge golden file: sends the same requests to engine/bridge.py that the app sends, over the fixtures of the swap and table tests (run those generators first),
and stores every reply. `cargo test --test bridge_golden` feeds the Rust bridge the same lines. $T = tests dir, $O = a fresh output folder."""
import sys, os, json, subprocess, tempfile, shutil
ROOT = os.path.dirname(os.path.abspath(__file__)); T = os.path.join(ROOT, 'crates/rms-core/tests'); OUT = os.path.join(T, 'bridge')
sw, tb = '$T/swap/', '$T/tables/'
R = []
def req(cmd, **a): R.append(dict(cmd=cmd, args=a))
ids = sw + 'v1-ids.md'
req('scan', vanilla=sw + 'v1', ids=ids); req('scan', vanilla=sw + 'v1'); req('scan', vanilla=sw + 'nope'); req('scan', vanilla=''); req('scan', vanilla=sw + 'v5', ids=sw + 'v5-ids.md'); req('scan', vanilla=sw + 'v2'); req('scan', vanilla=sw + 'v8'); req('scan', vanilla=sw + 'v1', ids=sw + 'missing.md')
for v, ch, i in (('v1', '9999', ids), ('v2', '9999', ''), ('v5', '1014', sw + 'v5-ids.md'), ('v7', '9998', ''), ('v8', '9997', '')):
    req('hero', vanilla=sw + v, ids=i, char=ch); req('hero', vanilla=sw + v, ids=i, char=ch, light=True)
req('hero', vanilla=sw + 'v1', char='0000'); req('hero', vanilla=tb + 'v9', char='1014')
for nw, sfx, tg, oth in (('302', 'same', '001', False), ('302', '301', '001', True), ('303', 'default', '302', False), ('999', 'same', '001', False), ('302', '303', '001', False), ('', 'same', '001', False)):
    req('preflight', vanilla=sw + 'v1', ids=ids, char='9999', newSkin=nw, sfx=sfx, target=tg, others=oth)
req('preflight', vanilla=sw + 'v5', char='1014', newSkin='300', sfx='501'); req('preflight', vanilla=sw + 'v1', char='1234', newSkin='302')
def build(v, ch, nw, **k): k.setdefault('outDir', '$O'); req('build', vanilla=sw + v, char=ch, newSkin=nw, **k)
build('v1', '9999', '302'); build('v1', '9999', '302', name='my mod'); build('v1', '9999', '302', name='my:mod?'); build('v1', '9999', '302', name='a|b"c<d>e*f'); build('v1', '9999', '302', sfx='301', ids=ids); build('v1', '9999', '302', sfx='default'); build('v1', '9999', '303', target='302')
build('v1', '9999', '302', others=True); build('v1', '9999', '302', parts=dict(child=True, show=False, like=False)); build('v1', '9999', '302', parts=dict(soundTable=False)); build('v1', '9999', '302', sfx='301', parts=dict(anim=False))
build('v1', '9999', '302', sfx='301', parts=dict(soundTable=False, anim=False, gas=False)); build('v1', '9999', '302', parts=dict(others=True)); build('v2', '9999', '302'); build('v5', '1014', '300'); build('v5', '1014', '300', parts=dict(gas=False)); build('v5', '1014', '300', parts=dict(anim=False, soundTable=False), sfx='501')
build('v5', '1014', '300', parts=dict(soundTable=False), sfx='501', target='501'); build('v6', '1014', '501'); build('v1', '9999', '999'); build('v1', '9999', '302', target='302'); build('v1', '9999', '302', outDir='$T/nowhere')
build('v9', '9996', '004', sfx='504', voiceSkin='502'); build('v9', '9996', '004', sfx='504')
req('build', vanilla=sw + 'v1', char='9999', newSkin='302', outDir='$O', name='dup'); req('build', vanilla=sw + 'v1', char='9999', newSkin='302', outDir='$O', name='dup')
rec = lambda **k: dict(**k)
req('mvptable', out='$O/t1', mvpDir=tb + 'mvp', records=[rec(**{'char': '1011', 'skin': '304', 'target': '001'})])
req('mvptable', out='$O/t2', mvpDir=tb + 'mvp', records=[rec(**{'char': '1011', 'skin': '304', 'target': '001', 'mvp': False, 'bg': False}), rec(**{'char': '1012', 'skin': '400', 'target': '001'})])
req('mvptable', out='$O/t3', mvpDir=tb + 'skin', records=[rec(**{'char': '1011', 'skin': '506', 'target': '001', 'mvp': False, 'bg': True})])
req('mvptable', out='$O/t4', mvpDir=tb + 'voice', records=[rec(**{'char': '1016', 'skin': '502', 'target': '001', 'mvp': False, 'voice': '502', 'look': True})])
req('mvptable', out='$O/t5', mvpDir=tb + 'item', records=[rec(**{'char': '1048', 'skin': '399', 'target': '001', 'mvp': False, 'portrait': True, 'have': ['399']})])
req('mvptable', out='$O/t6', mvpDir=tb + 'hero', records=[rec(**{'char': '1048', 'skin': '306', 'target': '001', 'mvp': False, 'portrait': True, 'have': ['306'], 'sources': ['306']})])
req('mvptable', out='$O/t7', mvpDir=tb + 'empty', records=[rec(**{'char': '1011', 'skin': '304', 'target': '001'})]); req('mvptable', out='$O/t8', mvpDir=tb + 'mvp', records=[])
for sk in ('505', '506', '502', '999', '300'): req('mvpchain', vanilla=tb + 'v9', char='1014', skin=sk)
req('nosuchcommand')

def run(reqs, outdir):
    lines = ''.join(json.dumps(dict(id=i + 1, cmd=r['cmd'], args=json.loads(json.dumps(r['args']).replace('$T', T.replace('\\', '/')).replace('$O', outdir.replace('\\', '/'))))) + '\n' for i, r in enumerate(reqs))
    p = subprocess.run([sys.executable, '-u', os.path.join(ROOT, 'engine', 'bridge.py')], input=lines, capture_output=True, text=True, cwd=os.path.join(ROOT, 'engine'), timeout=600)
    return [json.loads(l) for l in p.stdout.split('\n') if l.strip()], p.stderr
outdir = tempfile.mkdtemp()
replies, err = run(R, outdir)
if err.strip(): print('stderr:', err[:500])
def back(s): return s.replace(T.replace('\\', '/'), '$T').replace(outdir.replace('\\', '/'), '$O')
def norm(o):
    if isinstance(o, dict): return {k: norm(v) for k, v in sorted(o.items())}
    if isinstance(o, list): return [norm(x) for x in o]
    if isinstance(o, str): return back(o)
    return o
with open(os.path.join(OUT, 'requests.jsonl'), 'w') as f:
    for i, r in enumerate(R): f.write(json.dumps(dict(id=i + 1, cmd=r['cmd'], args=r['args']), sort_keys=True) + '\n')
with open(os.path.join(OUT, 'golden.jsonl'), 'w') as f:
    for m in replies:
        if m.get('ok') is False: m = dict(id=m['id'], ok=False)      # error texts carry Python tracebacks; only the failure itself is compared
        m = dict(m)
        if 'result' in m and isinstance(m['result'], dict) and 'python' in m['result']: continue
        f.write(json.dumps(norm(m), sort_keys=True, ensure_ascii=False) + '\n')
print(len(R), 'requests,', len(replies), 'replies', sum(1 for m in replies if m.get('ok') is False), 'errors')
