#!/usr/bin/env python3
"""
bridge.py - JSON-lines bridge between the Electron UI and mrswap.py.

mrswap.py (the engine) is imported and called as-is; it is NOT modified.
Protocol (one JSON object per line):
  stdin : {"id": 1, "cmd": "scan", "args": {...}}
  stdout: {"id": 1, "event": "log", "line": "..."}          (zero or more, during builds)
          {"id": 1, "ok": true,  "result": {...}}            (exactly one per request)
          {"id": 1, "ok": false, "error": "..."}
"""
import argparse, contextlib, io, json, os, re, sys, threading, traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import mrswap  # noqa: E402  (engine, untouched)

for _s in (sys.stdin, sys.stdout):
    try: _s.reconfigure(encoding='utf-8')
    except Exception: pass

_OUT = sys.stdout
_WLOCK = threading.Lock()
_ENGINE_LOCK = threading.Lock()   # the engine keeps module-level caches and uses stdout: one job at a time


def send(obj):
    with _WLOCK:
        _OUT.write(json.dumps(obj, ensure_ascii=False) + '\n'); _OUT.flush()


class _Emit(io.TextIOBase):
    """captures the engine's print() output during a build and forwards it as log events"""
    def __init__(self, rid): self.rid = rid
    def write(self, s):
        for line in s.splitlines():
            if line.strip(): send({'id': self.rid, 'event': 'log', 'line': line})
        return len(s)


# ------------------------------------------------------------------ scanning
_CACHE = {}


def _clean_ids(ids):
    return ids if ids and os.path.isfile(ids) else ''


def _analyze(vanilla, ids, force=False):
    key = (os.path.abspath(vanilla), ids or '')
    if force or key not in _CACHE:
        _CACHE.clear()
        _CACHE[key] = mrswap.analyze_folder(vanilla, ids or None)
    return _CACHE[key]


def cmd_scan(a):
    vanilla, ids = a.get('vanilla') or '', _clean_ids(a.get('ids'))
    if not vanilla or not os.path.isdir(vanilla):
        return {'heroes': [], 'bpFiles': 0, 'tables': 0, 'error': 'folder not found'}
    mrswap._SOUND_CACHE.clear(); mrswap._GAS_CACHE.clear()
    info = _analyze(vanilla, ids, force=True)
    heroes = [{'id': c, 'name': h['name'], 'skinCount': max(len(h['full']) - 1, 0),
               'defaultOk': h['default_ok'], 'missing': h['missing'], 'skinIds': [x for x in h['full'] if x != '001']} for c, h in info['heroes'].items()]
    return {'heroes': heroes, 'bpFiles': info['bp_files'], 'tables': info['tables'],
            'childBps': sum(1 for k in mrswap.scan_vanilla(vanilla)[0] if k[2] == 'Child')}


def cmd_hero(a):
    """everything the UI needs for one hero (parses animations once, ~2 s, cached by the engine)"""
    vanilla, ids, char = a['vanilla'], _clean_ids(a.get('ids')), a['char']
    info = _analyze(vanilla, ids); h = info['heroes'][char]; names = info['skin_names']
    sound_skins = set(mrswap.sound_skins(vanilla, char, {(char, t): 1 for t in h['tables']}))
    sinf = mrswap.sound_info(vanilla, char); gas = mrswap.gas_info(vanilla, char)
    skins = []
    def _parent(s):                                          # the skin a recolor derives from (its sounds are the parent's), '' when it is not a recolor / unknown
        try:
            ch = mrswap.mvp_chain(vanilla, char, s); return ch[1] if len(ch) > 1 else ''
        except Exception: return ''
    for s in sorted(set(h['full']) | set(h['partial']) | set(h['missing'])):
        if s == '001': continue
        skins.append({'id': s, 'name': names.get(char + s, ''), 'complete': s in h['full'],
                      'sounds': s in sound_skins, 'soundTable': s in h['tables'],
                      'animSounds': sinf['tags'].get(mrswap.anim_tag(sinf, int(s)) or 0, 0), 'gas': s in gas['skins'],
                      'missingKinds': h['partial'].get(s, []),
                      'parent': '' if a.get('light') else _parent(s)})
    if a.get('light'):                                       # skin list only: do not remember the (still empty) sound info
        mrswap._SOUND_CACHE.pop((os.path.abspath(vanilla), char), None); mrswap._GAS_CACHE.pop((os.path.abspath(vanilla), char), None)
    return {'light': bool(a.get('light')), 'id': char, 'name': h['name'], 'defaultOk': h['default_ok'], 'skins': skins,
            'animAssets': sinf['assets'], 'hasGasRows': char in mrswap.GAS_ROWS,
            'gasRows': list(mrswap.GAS_ROWS.get(char, ())), 'gasDefault': bool(gas['default']),
            'soundSkins': sorted(sound_skins)}


def cmd_preflight(a):
    info = _analyze(a['vanilla'], _clean_ids(a.get('ids')))
    return [{'level': l, 'text': t} for l, t in mrswap.preflight(info, a['char'], a.get('newSkin'), a.get('sfx') or 'same', a.get('target') or '001', bool(a.get('others')))]


# ------------------------------------------------------------------ building
def _free_path(parent, name):
    p = os.path.join(parent, name); n = 2
    while os.path.exists(p): p = os.path.join(parent, '%s_%d' % (name, n)); n += 1
    return p


def cmd_build(a, rid):
    """Build a mod with mrswap.scratch_build, exactly as the original GUI did.

    If every sound part is switched on, the engine does the whole job itself (identical to the old tkinter app).
    If the user switched individual sound parts off, the engine's sound step is skipped (no_sfx) and only the wanted
    parts are applied afterwards by calling the engine's own functions (swap_animation_sounds / swap_gas_table /
    rewrite_asset). The engine file itself is never changed."""
    vanilla, ids, char, new_skin = a['vanilla'], _clean_ids(a.get('ids')), a['char'], a['newSkin']
    target = a.get('target') or '001'                          # skin that gets replaced; '001' = the default skin (original behaviour)
    sfx = a.get('sfx') or 'same'
    parts = a.get('parts') or {}
    replace = [k for k in ('child', 'show', 'like') if parts.get(k, True)]
    want = {k: bool(parts.get(k, True)) for k in ('soundTable', 'gas', 'anim')}
    parent = a.get('outDir') or HERE
    if not os.path.isdir(parent): raise ValueError('The output folder does not exist: ' + parent)
    name = re.sub(r'[\\/:*?"<>|]+', '_', (a.get('name') or '').strip()) or ('%s_%s_9999999_P' % (char, new_skin) if target == '001' else '%s_%s_on_%s_9999999_P' % (char, new_skin, target))
    out = _free_path(parent, name)

    def log(m):
        for l in str(m).splitlines(): send({'id': rid, 'event': 'log', 'line': l})

    sfx_eff = new_skin if sfx == 'same' else sfx
    deferred = sfx != 'default' and not all(want.values())      # sound parts applied by the bridge after the engine
    ns = argparse.Namespace(char=char, new_skin=new_skin, vanilla=vanilla, out=out, ids=ids or None,
                            no_sfx=(sfx == 'default') or deferred,
                            sfx_skin=(None if sfx == 'same' else sfx), voice_skin=(a.get('voiceSkin') or None), replace=','.join(replace) or 'none', target=target, follow=bool(a.get('others') or (a.get('parts') or {}).get('others')))
    log('Building %s: %s <- skin %s (sounds: %s) -> %s' % (char, 'default' if target == '001' else 'skin ' + target, new_skin, sfx, os.path.basename(out)))

    def elog(m):                       # hold back the engine's own check when the bridge re-checks after the sound parts
        for l in str(m).splitlines():
            if deferred and (l.startswith(('check:', 'chain ', 'SFX kept'))): continue
            log(l)

    with contextlib.redirect_stdout(_Emit(rid)):
        ok, err = mrswap.run_scratch(ns, elog)
        if err: raise RuntimeError(err)
        if deferred:
            tabs = mrswap.scan_vanilla(vanilla)[1]; D = char + target
            if want['soundTable'] and (char, sfx_eff) in tabs:
                src = tabs[(char, sfx_eff)]; X = char + sfx_eff
                pk = '/Game/Marvel/Characters/%s/%s/%s_SoundTable' % (char, X, X)
                def f(n):
                    if n == pk: return '/Game/Marvel/Characters/%s/%s/%s_SoundTable' % (char, D, D)
                    return D + '_SoundTable' if n == X + '_SoundTable' else n
                mrswap.write(out, char, D, D + '_SoundTable', mrswap.rewrite_asset(src, f), src)
                log("SFX default SoundTable <- skin %s SoundTable" % sfx_eff)
            if want['anim'] and mrswap.anim_tag(mrswap.sound_info(vanilla, char), int(sfx_eff)):
                mrswap.swap_animation_sounds(ns, char, sfx_eff, log)
                mrswap.swap_costume_sounds(ns, char, sfx_eff, log)
                mrswap.swap_breath(ns, char, sfx_eff, log)
            if want['gas'] and char in mrswap.GAS_ROWS:
                mrswap.swap_gas_table(ns, char, sfx_eff, log)
            ok = bool(mrswap.check_output(out, char, log, target)) and ok
    at = ''                                                      # the tag the chosen sounds carry inside the animations (002 -> 502 for a skin with its own SoundTable); No Shake's montages need the same one
    try:
        if want['anim'] and sfx != 'default' and re.fullmatch(r'\d{3}', sfx_eff): at = str(mrswap.anim_tag(mrswap.sound_info(vanilla, char), int(sfx_eff)) or '')
    except Exception: at = ''
    return {'ok': bool(ok), 'out': out, 'name': os.path.basename(out), 'animTag': at}


def cmd_mvptable(a):
    """the one table mod for every hero with an MVP scene / costume background swap: a['records'] = [{char, skin, target, sources, mvp, bg}]"""
    lines = []; recs = a['records']; n = 0
    mv = [r for r in recs if r.get('mvp', True)]; bg = [r for r in recs if r.get('bg')]
    if mv: n += mrswap.build_mvp_table(a['out'], a['mvpDir'], mv, lines.append)
    if bg: n += mrswap.build_skin_table(a['out'], a['mvpDir'], bg, lines.append)
    vo = [r for r in recs if r.get('voice') or r.get('look')]
    if vo: n += mrswap.build_voice_table(a['out'], a['mvpDir'], vo, lines.append)
    if vo and a.get('vanilla'): n += mrswap.build_anim_files(a['out'], a['mvpDir'], a['vanilla'], vo, lines.append)       # the default's animation data files, replaced (needs the extracted game files)
    pt = [r for r in recs if r.get('portrait')]
    if pt: n += mrswap.build_item_table(a['out'], a['mvpDir'], pt, lines.append) + mrswap.build_hero_table(a['out'], a['mvpDir'], pt, lines.append)
    return {'ok': n > 0, 'edits': n, 'log': lines}

def cmd_mvpchain(a):
    return {'chain': mrswap.mvp_chain(a['vanilla'], a['char'], a['skin'])}


CMDS = {'mvpchain': cmd_mvpchain, 'mvptable': cmd_mvptable, 'scan': cmd_scan, 'hero': cmd_hero, 'preflight': cmd_preflight,
        'ping': lambda a: {'python': sys.version.split()[0]}}


def handle(req):
    rid, cmd, args = req.get('id'), req.get('cmd'), req.get('args') or {}
    try:
        with _ENGINE_LOCK:
            res = cmd_build(args, rid) if cmd == 'build' else CMDS[cmd](args)
        send({'id': rid, 'ok': True, 'result': res})
    except Exception as e:
        tb = traceback.extract_tb(e.__traceback__); where = ' [%s:%d %s]' % (os.path.basename(tb[-1].filename), tb[-1].lineno, tb[-1].name) if tb else ''
        send({'id': rid, 'ok': False, 'error': '%s: %s%s' % (type(e).__name__, e, where), 'trace': traceback.format_exc()})


def main():
    workers = []
    for line in sys.stdin:
        line = line.strip()
        if not line: continue
        try: req = json.loads(line)
        except Exception: continue
        t = threading.Thread(target=handle, args=(req,), daemon=True); t.start(); workers.append(t)
    for t in workers: t.join()                  # stdin closed: let running jobs finish


if __name__ == '__main__':
    main()
