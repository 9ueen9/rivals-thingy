"""Packs the fixture folders of the golden tests (crates/rms-core/tests/swap and tables, hundreds of tiny files) into one file each, so the repo stays
easy to upload: tests/swap.pack and tests/tables.pack. `python3 pack-fixtures.py` packs; with --rm the folders are deleted afterwards.
Format: repeated [u32 path length][path][u64 data length][data]. The tests unpack into a temp folder."""
import os, struct, sys, shutil
T = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'crates/rms-core/tests')
for name in ('swap', 'tables'):
    d = os.path.join(T, name)
    if not os.path.isdir(d): continue
    with open(d + '.pack', 'wb') as f:
        n = 0
        for dp, dn, fs in os.walk(d):
            dn.sort()
            for x in sorted(fs):
                p = os.path.join(dp, x); rel = os.path.relpath(p, d).replace(os.sep, '/').encode(); b = open(p, 'rb').read()
                f.write(struct.pack('<I', len(rel)) + rel + struct.pack('<Q', len(b)) + b); n += 1
    print(name, n, 'files ->', os.path.getsize(d + '.pack'), 'bytes')
    if '--rm' in sys.argv: shutil.rmtree(d)
