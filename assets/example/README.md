# Example object dictionary (test assets)

A fictional device ("Example Vendor" / "Example Device") that uses most of
what CANopenEditor and CanFestival can express. The golden tests compare
Dictator's importers, exporters and generators against what the original
tools produce from it. No real project data.

## Files

| File | Made by | From |
| --- | --- | --- |
| `example.xdd` | CANopenEditor v4.2.3 | the source; edit it in CANopenEditor |
| `example.eds` | CANopenEditor | `example.xdd` |
| `example-cia.dcf` | CANopenEditor (DCF export) | `example.xdd` |
| `example.md` | CANopenEditor (documentation export) | `example.xdd` |
| `OD.c`, `OD.h` | CANopenEditor (CANopenNode v4 exporter) | `example.xdd` |
| `example.od` | CanFestival objdictedit, via `canfestival_chain.py` | `example.eds` |
| `example.dcf` | upstream CanFestival objdictedit, via `canfestival_upstream_chain.py` | `example.eds` |
| `ObjDict.c`, `ObjDict.h` | CanFestival gen_cfile, via `canfestival_chain.py` | `example.od` |
| `upstream/ObjDict.c`, `upstream/ObjDict.h` | upstream CanFestival gen_cfile, via `canfestival_upstream_chain.py` | `example.eds` |
| `example.objdict` | Dictator | `example.xdd` plus the CanFestival settings below |
| `docs/example.md`, the block at the end of this file | Dictator, checked by CI and a test | `example.objdict` |

## Regenerating

After changing `example.xdd` (CANopenEditor's command line runs on macOS
with `dotnet`; the GUI export menu gives the same files):

```sh
cd assets/example
E() { dotnet ~/tools/CANopenEditor-v4/net8.0/EDSSharp.dll "$@"; }
E --infile example.xdd --outfile example.eds
E --infile example.xdd --outfile example-cia.dcf
E --infile example.xdd --outfile OD.c --type CanOpenNodeV4
E --infile example.xdd --outfile example.md --type DocumentationMarkup
container exec co_stack_gen python2.7 /workdir/assets/example/canfestival_chain.py \
    /workdir/assets/example/example.eds /workdir/assets/example/example.od \
    /workdir/assets/example/ObjDict.c
container run --rm --cpus 2 -v "$PWD/../..":/workdir -v "$CANFESTIVAL":/cf python:3-slim \
    python3 /workdir/assets/example/canfestival_upstream_chain.py \
    /workdir/assets/example/example.eds /workdir/assets/example/example.dcf \
    /workdir/assets/example/upstream/ObjDict.c
```

`CANFESTIVAL` is a checkout of `beremiz/canfestival` at
`c41b9cc7224398cc8f5a3b853f3743b395d02222`. The command also writes the upstream
`ObjDict.c`/`.h` (upstream gen_cfile) under `assets/example/upstream/`, the
reference for `--stack canfestival`.

Then re-import `example.objdict` with Dictator and set the CanFestival
settings again (the test `checked_in_sample_project_matches_xdd` says
which), and update the docs:

```sh
dictator export assets/example/example.objdict --md assets/example/docs/example.md --readme assets/example/README.md
```

## What it covers

- every basic data type as a VAR (0x2000-0x200E), every access kind
  (`ro`, `wo`, `rw`, `rwr`, `rww`, `const`), PDO mapping `no` / `optional` /
  `tpdo` / `rpdo`, limits, `$NODEID` formulas in communication and
  manufacturer objects
- ARRAYs, RECORDs with holes (CANopenNode v4 PDO parameters, 0x2101),
  RPDO/TPDO mappings including a dummy entry, disabled objects (0x1013,
  0x1029, 0x2FFF)
- CANopenNode properties: storage groups (incl. a custom `PERSIST_APP`),
  count labels, `CO_flagsPDO`, `CO_stringLengthMin`, LSS slave, dummy usage
- multi-line descriptions with markup characters, quotes and a non-ASCII
  character

CanFestival side, set in `canfestival_chain.py` as a user would in
objdictedit: node name `ExampleDevice`, callbacks on 0x2000, 0x2006, 0x2101,
0x2102, 0x6200, save flags on 0x2012 and 0x2102 subs 1-3, and every limit
(0x2001, 0x2006, 0x2009, 0x2101 sub 2, 0x2102 subs 1 and 3) as a user
value-range type, 0xA0-0xA5. Upstream's gen_cfile fails on the two REAL32
ones, so its C reference leaves them out. The co_stack chain also sets
`buffer_size` where the project has `CO_stringLengthMin` (0x200B and
0x2101 sub 6); upstream has no such setting. Left out there:
0x200D (CanFestival has no UNICODE_STRING) and 0x200E (gen_cfile refuses a
mapped DOMAIN without an initial value). The octet string 0x200C is set back
to `01 02 03 04` because CanFestival's EDS parser reads CANopenEditor's
`01020304` as an octal number.

## Tool behaviour found while making these

- CANopenEditor writes OCTET_STRING and DOMAIN alike as `BITSTRING` in XDD
  and tells them apart by the default value (with one: OCTET_STRING).
- In EDS it writes the octet string default without spaces, and
  `;TPDODetectCos=1` only on VARs.
- Its documentation export shows only `type=` for RPDOs, and `(len=N)` after
  string types with `CO_stringLengthMin`. Run under .NET 8 on macOS, it puts
  a narrow no-break space (U+202F) before AM/PM.
- Upstream CanFestival's DCF writer drops the index-level 0x2102 callback when
  that index also has per-subindex parameters.
- gen_cfile writes negative numbers as `0x-64` (not valid C) and a doubled
  `const CONSTSTORE`; the tests undo both in the reference before comparing.

<!-- dictator:begin example.objdict -->
## Object dictionary

**Example Device** by Example Vendor: 60 objects. See [docs/example.md](docs/example.md).
<!-- dictator:end example.objdict -->
