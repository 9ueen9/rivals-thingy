"""rewrite_asset must change only the name count and the names-referenced count, not other header fields that happen to equal the old name count."""
import os, sys, struct, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', 'engine')); sys.path.insert(0, os.path.dirname(__file__))
import mrswap, synth
names = ['Zero', 'Class', 'Pkg', 'Foo_302', 'Foo_001', 'Bar_302', 'Bar_001']          # the last four merge pairwise
b = bytearray(synth.build_uasset('/Game/X', names, [], [], namesref=3))
# summary tail: put a field that equals the name count (like a preload dependency count) at tail+40
head_fixed = 28 + 4 + len(synth.fstr('/Game/X')) + 4 + 8 + 16 + 16 + 20
struct.pack_into('<i', b, head_fixed + 40, len(names))
d = tempfile.mkdtemp(); p = os.path.join(d, 'X.uasset'); open(p, 'wb').write(b); open(p[:-7] + '.uexp', 'wb').write(b'\0' * 16)
out = mrswap.rewrite_asset(p, lambda n: n.replace('_302', '_001'))
assert out is not None
assert struct.unpack_from('<i', out, head_fixed + 40)[0] == len(names), 'an unrelated count equal to the name count was changed'
assert struct.unpack_from('<i', out, 28 + 4 + len(synth.fstr('/Game/X')) + 4)[0] < len(names), 'name count should have dropped'
print('count ok')
