# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Make crates/canopen-dictator-canfestival/src/profiles.rs from CanFestival's
# device profiles (beremiz/canfestival at the commit in
# assets/example/README.md). The .prf files are Python source; they are parsed
# here, not run.
#
#   python3 tools/objdictgen/profiles.py CANFESTIVAL/objdictgen/config/*.prf \
#       > crates/canopen-dictator-canfestival/src/profiles.rs
import ast, json, os, sys

STRUCTS = ("var", "array", "rec", "pluriarray", "plurirec")


def literal(n):
    if isinstance(n, ast.Dict):
        return {literal(k): literal(v) for k, v in zip(n.keys, n.values)}
    if isinstance(n, ast.List):
        return [literal(v) for v in n.elts]
    if isinstance(n, ast.Name) and n.id in STRUCTS:
        return n.id.upper()
    return ast.literal_eval(n)


def sub(v):
    args = f'{json.dumps(v["name"])}, 0x{v["type"]:02X}, "{v["access"]}"'
    f = "sp" if v["pdo"] else "s"
    return f'{f}n({args}, 0x{v["nbmax"]:X})' if "nbmax" in v else f"{f}({args})"


def entry(index, v):
    subs = ", ".join(map(sub, v["values"]))
    e = f'e(0x{index:04X}, {json.dumps(v["name"])}, {v["struct"]}, &[{subs}])'
    if "nbmax" in v:
        e = f'step(pluri({e}, {v["nbmax"]}), {v["incr"]})'
    return f"need({e})" if v["need"] else e


print("""// SPDX-License-Identifier: LGPL-2.1-or-later
// Part of the Rust port of CanFestival objdictgen; see lib.rs for copyright.

//! CanFestival's device profiles (`objdictgen/config/*.prf`), typos included:
//! the names end up in the C. Made by tools/objdictgen/profiles.py.

use crate::ds301::*;""")
for path in sorted(sys.argv[1:]):
    name = os.path.basename(path)[:-4]
    tree = ast.parse(open(path, encoding="utf-8").read())
    mapping = next(a.value for a in tree.body
                   if isinstance(a, ast.Assign) and a.targets[0].id == "Mapping")
    print(f'\npub const {name.replace("-", "")}: &[EntryInfo] = &[')
    for index, v in sorted(literal(mapping).items()):
        print(f"    {entry(index, v)},")
    print("];")
