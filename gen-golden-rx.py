"""Writes tests/rx/cases.txt and golden.txt: what Python's `re` answers for the patterns the engine uses (and a few stress cases).
Rust's rx.rs must give the same answers: `cargo test --test rx_golden`."""
import re, os, itertools
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'crates/rms-core/tests/rx')
char = '1048'
PATS = [
 r'_(Child|Like|Show)BP\.uasset$', r'^/Game/Marvel/Characters/1048/1048001/1048001_(Child|Like|Show)BP$', r'^/Game/Marvel/Characters/1048/1048304/1048304_ChildBP$',
 r'^(Default__)?1048304_ChildBP_C$', r'^(\d{4})(\d{3})_((?:[A-Z][A-Za-z]+_){0,2}(?:\d{5}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?)\.uasset$',
 r'^((?:[A-Z][A-Za-z]+_){0,2})(?:(\d{5})_)?(Child|Show|Like)(?:BP|Actor_BP)(?:_([A-Z][a-z]+))?$', r'^\d{7}_', r'BP(?=(?:_[A-Z][a-z]+)?$)',
 r'^(\d{4})(\d{3})_SoundTable\.uasset$', r'\d{7}', r'\d{4}', r'^sfx_1048304_', r'(?:^|/)1048/1048001/(?:Animations|Weapons)(?:/|$)',
 r'^1048(\d{3})_GAS_SoundTable\.uasset$', r'(?<![0-9])1048\d{3}(?=_GAS_SoundTable$)', r'^/Game/Marvel/Characters/1048/1048001/(?:[^/]+/)*1048001_(?:[A-Z][A-Za-z]+_){0,2}(?:\d{5}_)?(?:Child|Show|Like)(?:BP|Actor_BP)(?:_[A-Z][a-z]+)?$',
 r'/Characters/\d{4}/\d{7}/((?:[^/]+/)*)[^/]+$', r'\.(uasset|umap|uexp|ubulk|uptnl)$', r'(?<!\d)1048304(?!\d)', r'(?<!\d)1048304(\d{3})(?!\d)', r'mvp', r'LS_1048304(\d{3})_MVP\.uasset$',
 r'Animations/Mvp/MVP_(1048\d{3})309\.uasset$', r'/(Environment|Maps)/', r'/LS_[^/]*_MVP\.uasset$', r'/LS_\d{7}(\d{3})_MVP\.uasset$', r'^Marvel/Content/', r'\.[^./]+$',
 r'^/Game/Marvel/Characters/1048/1048(\d{3})/', r'^img_heroportrait_1048\d{3}0010_[A-Za-z0-9]+$', r'^ps', r'/%s\d{3}_(?:\d{5}_)?(Child|Show|Like)(BP|BQ|Actor_BP|Actor_BQ)(_[A-Z][a-z]+)?$' % char,
 r'^1048001_(?:\d{5}_)?(Child|Show|Like)(BP|BQ|Actor_BP|Actor_BQ)(_[A-Z][a-z]+)?$', r'a*?b', r'(a|ab)(c|bcd)(d*)', r'x*', r'(a+)+b', r'^$', r'[^/]+', r'[A-Za-z0-9_.-]+', r'\bfoo\b', r'(?i)x', r'a{2,3}', r'a{2}', r'a{,2}', r'a{x', r'(?:ab)+?c', r'(a)|(b)', r'(?<=ab)c', r'(?<!ab)c', r'(?=a)a', r'(?!a).', r'.*', r'.+?x', r'\s+$', r'b$', r'^ab$', r'[\d.]+', r'[^\d\s]+',
]
TEXTS = ['', 'a', 'abc', 'aab', 'aaab', 'abcd', 'foo bar foo', 'x', 'xx', 'ab\n', 'ab\ncd',
 '1048001_ChildBP.uasset', '1048304_ShowBP.uasset', '1048304_LikeBP.uasset', '1048304_ChildBP_Vanguard.uasset', '1016001_PhantomSummoned_ChildBP.uasset', '1011001_10111_ChildBP.uasset', '1024001_CrowStorm_ChildActor_BP.uasset', '1024001_ChildActor_BP.uasset',
 '1048304_SoundTable.uasset', '/Game/Marvel/Characters/1048/1048001/1048001_ChildBP', '/Game/Marvel/Characters/1048/1048001/1048001_ShowBP', '/Game/Marvel/Characters/1048/1048304/1048304_ChildBP', '/Game/Marvel/Characters/1048/1048001/CrowStorm/1048001_CrowStorm_ChildActor_BP',
 '1048304_ChildBP_C', 'Default__1048304_ChildBP_C', 'Default__1048001_ChildBP_C', 'ChildBP', 'ChildBP_Vanguard', '10111_ChildBP', 'Hero_Phoenix_ChildBP', '1048001_ChildBP_Vanguard', '1048001_ChildBQ_Vanguard', '1048001_ShowBQ',
 'Marvel/Content/Marvel/Characters/1048/1048001/Animations/x.uasset', 'C:\\x/Marvel/Characters/1048/1048001/Animations', 'Marvel/Characters/1048/1048001/Weapons/a/b', 'x/1048/1048001/Weapons', 'x/1048/1048001/Animations/y', 'x/1048/10480011/Animations',
 '/Marvel/Content/Marvel/Characters/1048/1048304/1048304_ChildBP.uasset', 'Marvel/Content/Marvel/Characters/1048/1048304/Skins/x', '1048304_GAS_SoundTable', '1048304_GAS_SoundTable.uasset', '1048001_GAS_SoundTable.uasset', '11048304_GAS_SoundTable', '10481234_GAS_SoundTable',
 'Marvel/Content/Marvel/Animations/Mvp/MVP_1048304309.uasset', 'Animations/Mvp/MVP_1048304309.uasset', 'Maps/Lobby/x', 'a/Environment/b', 'a/Maps/b', 'LS_1048304309_MVP.uasset', 'x/LS_1048304309_MVP.uasset', 'x/LS_1048304_MVP.uasset', 'x/LS_a_MVP.uasset',
 '1048304309', 'a1048304b', '1048304', '10483040', '1048304309x', 'mvp MVP Mvp', 'img_heroportrait_10480010_portrait', 'img_heroportrait_10480010_small2', 'img_heroportrait_10480010_', 'psMarvel', 'ps1048304',
 'x.y', 'x.y.z', 'x/y.z', 'a.b/c', 'a b\t', ' ', '12.5', 'abc 12 def', 'foo', 'foobar', 'a foo b', 'aXb', 'ABX', '1048304_Show', '__x', 'a_b-c.d', 'a{x', 'b', 'bc', 'abab c', 'ababc']
enc = lambda x: x.replace('\\', '\\\\').replace('\n', '\\n').replace('\t', '\\t')
os.makedirs(D, exist_ok=True)
with open(os.path.join(D, 'cases.txt'), 'w') as cf, open(os.path.join(D, 'golden.txt'), 'w') as gf:
    for pat in PATS:
        ic = pat.startswith('(?i)')
        rx = re.compile(pat[4:] if ic else pat, re.I if ic else 0)
        for t in TEXTS:
            cf.write('%s\t%d\t%s\n' % (pat[4:] if ic else pat, ic, enc(t)))
            def g(m):
                if not m: return '-'
                return '%d:%d|%s' % (m.start(), m.end(), '|'.join('~' if x is None else x for x in [m.group(0)] + list(m.groups())))
            s = rx.search(t); mm = rx.match(t); fm = rx.fullmatch(t)
            it = ';'.join('%d:%d' % (m.start(), m.end()) for m in rx.finditer(t))
            sb = rx.sub(lambda m: '<' + m.group(0) + '>', t)
            gf.write('%s\t%s\t%s\t%s\t%s\n' % (enc(g(s)), enc(g(mm)), enc(g(fm)), it, enc(sb)))
print('cases', len(PATS) * len(TEXTS))
