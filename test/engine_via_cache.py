import sys, os, argparse; here = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(here, '..', 'engine'))
import mrswap
cache, work = sys.argv[1], sys.argv[2]
info = mrswap.analyze_folder(cache); assert info['heroes']['9999']['default_ok'], info
out = os.path.join(work, 'mod'); os.makedirs(work, exist_ok=True)
ok = mrswap.scratch_build(argparse.Namespace(char='9999', new_skin='302', vanilla=cache, out=out, ids=None, no_sfx=False, sfx_skin=None, replace='child,show,like', target='001'), lambda m: None)
assert ok; print(out)
