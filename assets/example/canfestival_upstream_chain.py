# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Make the current upstream CanFestival references of the example set:
# EDS -> objdictedit import -> CanFestival settings -> .dcf and gen_cfile.
# Python 3, with beremiz/canfestival's objdictgen (no wxPython needed) at the
# commit given in README.md, mounted at /cf:
#
#   container run --rm --cpus 2 -v "$PWD":/workdir -v CANFESTIVAL:/cf python:3-slim \
#       python3 /workdir/assets/example/canfestival_upstream_chain.py \
#       /workdir/assets/example/example.eds /workdir/assets/example/example.dcf \
#       /workdir/assets/example/upstream/ObjDict.c
import builtins, io, os, sys
sys.path.insert(0, "/cf/objdictgen")
builtins._ = lambda s: s
from nodemanager import NodeManager
import gen_cfile
eds, dcf, c = sys.argv[1:4]
real = sys.stdout; sys.stdout = io.StringIO()  # eds_utils prints a lot
m = NodeManager()
r = m.ImportCurrentFromEDSFile(eds)
sys.stdout = real
if isinstance(r, str):
    sys.exit("IMPORT FAILED: " + r)
n = m.CurrentNode
# The same CanFestival-only settings as canfestival_chain.py.
n.SetNodeName("ExampleDevice")
n.SetEntry(0x200C, 0, "01 02 03 04")
for index in (0x200D, 0x200E):
    n.RemoveEntry(index)
    n.RemoveMappingEntry(index)
for index in (0x2000, 0x2006, 0x2101, 0x2102, 0x6200):
    n.SetParamsEntry(index, callback=True)
n.SetParamsEntry(0x2012, save=True)
for sub in (1, 2, 3):
    n.SetParamsEntry(0x2102, sub, save=True)
# The example's limits as user value-range types (objdictedit: Add User
# Type), each picked as the type of its subindex.
LIMITS = {(0x2001, 0): (0x02, -10, 10), (0x2006, 0): (0x06, 0, 2000),
          (0x2009, 0): (0x08, -100, 100), (0x2101, 2): (0x04, -1000000, 1000000),
          (0x2102, 1): (0x08, 0, 1), (0x2102, 3): (0x05, 0, 3)}
def add_user_types(limits):
    for (index, sub), (ty, lo, hi) in sorted(limits.items()):
        m.AddUserTypeToCurrent(ty, lo, hi, 0)
        n.UserMapping[index]["values"][sub]["type"] = max(i for i in n.Dictionary if i < 0x1000)
add_user_types(LIMITS)
if not m.SaveCurrentInFile(dcf):
    sys.exit("SAVE FAILED")
# gen_cfile fails on a REAL user type ("%X requires an integer"), so the C
# reference keeps those subindexes plain REAL32, with the other types renumbered.
for index in [i for i in n.Dictionary if i < 0x1000]:
    n.RemoveEntry(index)
    n.RemoveMappingEntry(index)
for (index, sub), (ty, lo, hi) in LIMITS.items():
    n.UserMapping[index]["values"][sub]["type"] = ty
add_user_types({k: v for k, v in LIMITS.items() if v[0] != 0x08})
os.makedirs(os.path.dirname(c), exist_ok=True)
print("gen_cfile:", gen_cfile.GenerateFile(c, n))
