import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import synth
synth.make_vanilla(sys.argv[1], anims=True)
