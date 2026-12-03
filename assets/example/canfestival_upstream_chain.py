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
if not m.SaveCurrentInFile(dcf):
    sys.exit("SAVE FAILED")
os.makedirs(os.path.dirname(c), exist_ok=True)
print("gen_cfile:", gen_cfile.GenerateFile(c, n))
