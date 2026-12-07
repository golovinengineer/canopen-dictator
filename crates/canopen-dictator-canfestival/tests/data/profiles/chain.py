# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Make the profile references: a DS-401 master with DS-302, created like
# objdictedit's New dialog does, saved and run through gen_cfile. Run by
# co_stack's objdictgen (Python 2) and current upstream
# CanFestival's (Python 3); assets/example/README.md tells how
# to get both.
#
#   python2.7 chain.py CO_OBJDICTGEN /out/profiles.od /out/co_stack/ObjDict.c
#   python3 chain.py CANFESTIVAL/objdictgen /out/profiles.dcf /out/upstream/ObjDict.c
from __future__ import print_function
import os, sys
try:
    import builtins
except ImportError:
    import __builtin__ as builtins
builtins._ = lambda s: s
gen, project, c = sys.argv[1:4]
os.chdir(gen); sys.path.insert(0, gen)
from nodemanager import NodeManager
import gen_cfile
m = NodeManager()
r = m.CreateNewNode("ExampleDevice", 0, "master", "", "DS-401", "config/DS-401.prf",
                    "Heartbeat", ["DS302"])
if not isinstance(r, int):
    sys.exit("FAILED: %s" % r)
n = m.CurrentNode
# REC, PLURIREC at its base and second index, REAL32, and VAR; DS-302's
# DOMAIN REC (not mapped) and ARRAY.
VALUES = {0x6000: [1, 2], 0x6020: [True, False, True], 0x6021: [False], 0x6200: [3, 4],
          0x6423: True, 0x6422: [7], 0x6442: [1.5, -2.0],
          0x1F22: ["xy", "xyz"], 0x1F52: [5, 6]}
m.ManageEntriesOfCurrent([i for i in sorted(VALUES) if not n.IsEntry(i)], [])
for index, value in VALUES.items():
    n.RemoveEntry(index)
    if isinstance(value, list):
        n.AddEntry(index, value=[])
        for sub, v in enumerate(value):
            n.AddEntry(index, sub + 1, v)
    else:
        n.AddEntry(index, 0, value)
n.SetEntry(0x1000, 0, 0x00030191)
print("saved", m.SaveCurrentInFile(project))
print("gen_cfile:", gen_cfile.GenerateFile(c, n))
