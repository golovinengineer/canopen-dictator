# Dictator: architecture and notes

Design decisions and notes on each file format, for whoever works on
Dictator. Planned work and bugs live in the
[issue tracker](https://github.com/golovinengineer/canopen-dictator/issues); add
findings here rather than rediscovering them.

## Goal

One native app (Rust + Slint) that replaces the chain
CANopenEditor (`.xdd`) -> EDS -> CanFestival `objdictedit.py` (Python 2 in
Docker) -> `gen_cfile.py`: edit the object dictionary in a git-friendly
project file and export EDS, CanFestival-compatible C and Markdown docs.
CANopenNode v4 C is generated as CANopenEditor writes it, and an XDD takes a
project back to CANopenEditor.

## Decisions

| Decision | Why |
| --- | --- |
| Native project file is TOML (`*.objdict`), XDD only for exchange with CANopenEditor | XDD splits each object over three XML sections and rewrites timestamps on save, so diffs are unreadable |
| Hand-written TOML writer, one line per subindex, no column padding, no timestamps | Stable output; a change touches only the lines it concerns |
| C output must equal what the old chain produced | Firmware references the generated symbols; verified against gen_cfile output in `assets/example/` |
| CanFestival settings (node name/id/type, callbacks, save flags) are first-class project fields | XDD has no place for them |
| Callbacks default to off | CanFestival's own default; enabled per object |
| Exports use the project's `created` time for creation *and* modification | Re-exporting an unchanged project gives byte-identical files |
| Workspace of four crates; `canopen-dictator-canfestival` is LGPL-2.1-or-later, the rest MIT OR Apache-2.0 | The C generator is a port of LGPL CanFestival code and cannot be relicensed; keeping it in its own crate leaves everything else permissive. CANopenNode and CANopenEditor formats live in `canopen-dictator-canopennode`; `canopen-dictator-core` keeps the model, the project file and the tool-neutral exports |
| `STACK canfestival` (CMake) and `--stack canfestival` mean current upstream CanFestival, `co_stack` its fork | Up to 0.4 `STACK canfestival` generated co_stack C; 0.5 refused it; a 0.4 build moved straight to 0.6 fails to compile against co_stack headers rather than switching stacks silently. `--c` without `--stack` stays co_stack for existing scripts |
| Slint used under its Royalty-free License 2.0, attribution via `AboutSlint` in the About dialog | Desktop use is free under any app licence; the GPLv3 option would force GPL on the whole binary |

## Notes

### Two front ends, one editing session

`canopen_dictator_core::editor::Editor` owns the dictionary, the file path, the
saved copy (for dirty tracking), the selection and the filter. Both
`src/gui.rs` and `src/tui/` call it with the same string field keys and
text values; put new editing behaviour there, not in a front end, so both
get it. Front ends keep only presentation: Slint models and `rfd` dialogs in
the GUI; focus, inline inputs, prompts and popups in the TUI. Both run in
one process: there is no client/server split, since nothing needs to be
shared between processes. During GUI work use `cargo run -- --gui`, as a
plain `cargo run` from a terminal now opens the TUI.

### Project file format

Documented at the top of `crates/canopen-dictator-core/src/project.rs`; `assets/example/example.objdict`
is a full example. A VAR keeps its value fields on the object table; ARRAY and
RECORD have a `sub = [ {...}, ]` array with sub 0 written explicitly, and
per-subindex descriptions in `[object.0xNNNN.doc]`. Defaults and limits are
strings so `0x22000508` and `$NODEID+0x180` survive as typed. The optional
`[export]` table stores export setup; older Dictator builds ignore and drop it on
save, which is acceptable because it is setup rather than dictionary data.
A new `stack` or data type value needs no FORMAT_VERSION bump: older builds refuse an unknown one by name, and only in the projects that use it.

`format` versions the file. Raise `FORMAT_VERSION` when an older build would
misread a new key or meaning, or lose data that matters when it saves (older
builds drop unknown keys). An older format is migrated in memory on load; a
newer one is refused with a message to update Dictator. A file is saved in
the oldest format that holds its content, so mixed-version teams and CI
pinned to an older Dictator keep working until someone uses the new feature.
Format 2 added `boot_up_master`, `boot_up_slave` and `obj_flags`, which 0.5
would drop on save; format 1 reads as format 2 unchanged.
Format 3 added `srdo` and the CanFestival `profile` and `ds302`, which 0.6
would drop on save.

### What "CanFestival-compatible" means here

`crates/canopen-dictator-canfestival` is a port of CanFestival's `node.py`, `eds_utils.py` and
`gen_cfile.py` (reference copy: `co_objdictgen`). The old chain
imported an EDS, and that import, not the templates, decides most names:

- Indexes in CanFestival's DS-301 table (`ds301.rs`, 0x1000-0x1BFF) take entry
  name, sub-entry names, types, access and the callback flag from the table.
  The project's names for those objects never reach the C code
  (`_obj1800_COB_ID_used_by_PDO`, not "COB-ID used by TPDO"; 0x1008 is CONST
  whatever the project says).
- With `profile` or `ds302` set in `[canfestival]`, the same goes for the
  objects in that device profile or DS-302 (`profiles.rs`, from CanFestival's
  `config/*.prf`), looked up before the DS-301 table. An array of identical
  subindexes there is one C array (`<node>_Read_Inputs_8_Bit[2]`).
  CanFestival's EDS import turns the profile on by the number in 0x1000;
  Dictator only when the project says so, so that a device type doesn't rename
  C variables. `.od` and `.dcf` import sets both, unless the file defines
  its objects differently from Dictator's tables (for a `.dcf`: another kind or
  type, or an extra subindex); then they stay as the file has them. Two mapped
  objects that make the same C variable, as some in the profiles do, are an
  error.
- Every other ARRAY/RECORD becomes one variable per subindex
  (`<node>_<Object>_<Sub>`), sub 0 is a read-only UNS8 `Number of Entries`.
- Missing subindexes are filled with `Compatibility Entry` (see 0x1800 sub 4).
- Sub 0 in C is the highest subindex present, **not** the project default
  (0x1A00 has default 6 but the C says 8), and 0x1003 sub 0 is always 0.
- `$NODEID+x` is evaluated with the node id from `[canfestival]`.
- Disabled objects are left out of the C.

Deliberate differences from the Python tool: decimal defaults with a leading
zero are not read as octal; a negative default of a VAR below 0x2000 keeps its
sign; a CONST sub of a mapped record gets one `const CONSTSTORE`, not two;
the callback table of an object at 0x2000–0xBFFF carries the node name
(`<node>_<Object>_callbacks`), so two nodes from one project link together;
string and domain arrays are defined with `DICTATOR_NONSTRING` (defined at the
top of the `.c`: `__attribute__((nonstring))` where the compiler has it, else
empty): their text may fill the array, leaving no NUL, which `-Wextra`
(`-Wunterminated-string-initialization`) rejects.

### XDD import and export

In `crates/canopen-dictator-canopennode`. Each object is joined from
`CANopenObjectList` and `parameterList` via `uniqueIDRef`. A parameter has either a `<description>` or a `<label>`; the
label only repeats the name and is ignored. CANopenEditor writes OCTET_STRING
and DOMAIN alike as `BITSTRING` and tells them apart by the default value;
the import does the same (with a default: OCTET_STRING). More CANopenEditor
behaviour is listed in `assets/example/README.md`. XDD `noAccess` imports and exports as access `no`; formats without that value omit an all-`no` object.

The export writes everything the import reads, disabled objects included
(`CO_disabled`), laid out as CANopenEditor does: its golden test re-imports
the export of `example.xdd` and `DS301_profile.xpd` and compares the
projects, and compares the export with the original line by line. The lines
that differ: the generator comment; the times, which are the project's
`created` time for both creation and modification and carry no time zone,
since the project's time doesn't say which zone it is in; and the device
versions (`SW`/`FW`/`HW`), which the project doesn't keep and are written
empty. What XDD can't carry: CanFestival settings, callbacks and save flags;
the default of a DOMAIN (CANopenEditor writes DOMAIN as a `BITSTRING`
without a default, so one with a default would read back as OCTET_STRING);
an OCTET_STRING without a default reads back as DOMAIN (the export warns
about these two); a VAR's subindex name and description, which XDD keeps
only on the object.

### CANopenNode export

`crates/canopen-dictator-canopennode/src/gen_c.rs` writes CANopenNode v4
`OD.c`/`OD.h` as CANopenEditor's v4 exporter does, so the files can replace
its output. "CANopenEditor-compatible" means the same text after the
leading comment (CRLF aside): the tests compare with
`assets/example/OD.c`/`.h` (CANopenEditor 4.2.3) and with CANopenNode's own
example at commit `9b8beed` (`assets/canopennode/`, CANopenEditor 4.1, 22
disabled objects). Written
from CANopenNode's `doc/objectDictionary.md` and `301/CO_ODinterface.h` and
from those files. Rules worth knowing:

- Variables go into one structure per storage group (`OD_RAM` when the
  group is empty), groups in order of first use; C names are the object
  and sub names in camel case (`x1018_identity.vendor_ID`).
- `$NODEID+x` is written as `x`: CANopenNode adds the node-ID at run time.
- A sub-object without a default holds no data (`NULL`, no variable); so
  does every DOMAIN, and a string without a default or `CO_stringLengthMin`.
  A string's array has room for the longer of the two, plus a zero.
- Every `<name>_CNT_<label>` counts the objects with that count label, 0
  if none. `<name>_INIT_CONFIG` (for `CO_MULTIPLE_OD`) sets the
  `CO_config_t` members CANopenEditor knows from those counts and objects,
  0 or `NULL` for a missing one. CANopenNode takes the LSS, LEDs and
  gateway counts from `CO_CONFIG_*` only without `CO_MULTIPLE_OD`; with it
  they come from `CO_config_t`, so set them after `<name>_INIT_CONFIG`.
- The dictionary name (`--prefix`, default `OD`) starts every name of the
  dictionary: `OD_RAM`, `ODObjs`, `OD_ENTRY_H1000`, `OD_CNT_RPDO`, `OD_H`.
- `defaults.rs` holds CANopenNode's count labels for the standard objects
  (`doc/objectDictionary.md`) and the storage groups of its
  `DS301_profile.xpd`. `canopennode-defaults` writes them into the project
  where empty, disabled objects included, so the values show in diffs and
  stay editable; the export warns (with `--strict`: fails) when an enabled
  object's label differs from that table, or no enabled object has one of
  the labels single-dictionary `CANopen.c` needs exactly once (`NMT`, `EM`,
  `HB_PROD`, `EM_PROD`).
  The export runs it, and `check` with `--stack canopennode`, since the
  project doesn't name its stack yet. `tests/cmake` imports `example.od`,
  fills in the defaults, generates C with the CMake module's
  `STACK canopennode` and compiles CANopenNode's `CANopen.c` against it.

Deliberate differences and gaps: the leading comment is Dictator's and
uses the project's `created` time for both dates (no tool version, export
time or file names); ARRAYs of strings or domains are refused, and so are
RECORDs whose sub names don't give distinct C identifiers; there are
no SRDO attributes, since the project has no `CO_accessSRDO`; `CO_flagsPDO`
changes nothing in the output, as in CANopenEditor's. CANopenEditor's
`<name>_INIT_CONFIG` omits `ENTRY_H100C`/`ENTRY_H100D`; Dictator adds each
when that object is enabled, since node guarding needs CANopenNode ≥ 4.1,
and otherwise writes nothing for them, so 4.0 still builds.

### EDS import

The inverse of the EDS export. CANopenEditor's comment keys
`;StorageLocation` and `;TPDODetectCos` are read; octal defaults and limits
(`010`) are rewritten as decimal, since the project reads them as decimal.
A `CompactSubObj` array is expanded into subindexes (see the `eds` module
doc for where this differs from CANopenEditor); unknown data types fail the
import.

### `.od` import and export

An `.od` is CanFestival's `node.Node` saved with `gnosis.xml.pickle`
(`od/pickle.rs` reads and writes the subset it uses, including `refid`
back-references on reading). String values are not plain XML: gnosis writes
`repr()` of the XML-escaped bytes (`safe_string`: `\n`, `\\`, `\xc2\xb0`, `'`
as `&apos;`) and reads them back by `exec`ing a Python literal
(`unsafe_string`), so a raw line break in an attribute makes objdictedit
fail to open the file.
Names, types and access come from the file's `Profile` / `DS302` /
`UserMapping` tables, then from the DS-301 table, in that order, as in
`node.py`. Things to know:

- the node id in the file is ignored (objdictedit resets it to 0 on open);
- CanFestival's PDO flag is a bool, so mappable subs become `optional`;
- a VAR's sub name is replaced by the entry name (the project file keeps one
  name per VAR; differs for 0x1006 in the DS-301 table);
- per-entry string `buffer_size` becomes `string_length_min`; user value-range
  types become the type and limits of the sub-objects that use them;
- objects that were disabled in the XDD never reached the `.od`, so an `.od`
  import has fewer objects than the XDD import of the same project.

Export builds the node the way objdictedit's EDS import does
(`eds_utils.py: GenerateNode`): indexes in the DS-301 table, the project's
device profile or DS-302 get only a value, of the table's type (a subindex the
table doesn't have is an error), and the profile tables go into the `.od`; other
objects get a user mapping (`struct` 1 for VAR, 3 for ARRAY and RECORD alike,
so an ARRAY comes back as a RECORD), sub 0 `Number of Entries`,
`Compatibility Entry` in holes; missing values take the table default,
including the PDO COB-ID formula `{True:"$NODEID+0x%X80"%(base+1),...}`,
which the importer evaluates. Limits go out as user value-range types (numeric
sub-entries of user-mapped objects only). Not carried: other limits,
`rwr`/`rww`, TPDO vs RPDO, storage group, count label, device information
other than name and description, disabled objects. The object-level comment of an ARRAY/RECORD
is stored in `ParamsDictionary[index]["comment"]`, which objdictedit keeps
but does not show. Ids in the written file are sequential, so the same
project always gives the same bytes.

The export golden test clears descriptions before comparing, because
objdictedit's EDS import drops them.

To check an export in real objdictedit, the `objdictgen_img` image (built
from `tools/objdictgen/Dockerfile`, run with Apple's `container` as
`co_stack_gen`) mounts the repository at `/workdir`; write test files under
`target/` so nothing lands in `assets/`.

### Testing

`cargo test --workspace` runs the golden tests against `assets/example/`
(plain `cargo test` at the root only tests the app crate). That directory's
README says how each reference file was made and how to regenerate them.
The CanFestival tests leave out 0x200D and 0x200E, as the CanFestival
references do; the checked-in project carries the CanFestival settings
(node name, callbacks, save flags) that were set in objdictedit.

### UI work

`slint-viewer --check ui/main.slint` compiles the UI alone;
`slint-viewer --screenshot out.png --load-data data.json ui/main.slint`
renders it with fake `App` data. `row` is a reserved property name in Slint
components (grid placement), hence `item`.

## Licences

Settled (see Decisions and `README.md`). Keep in mind:

- code ported from CanFestival goes into `canopen-dictator-canfestival` only, with an
  `LGPL-2.1-or-later` SPDX header; `canopen-dictator-core` and `canopen-dictator-canopennode`
  must not depend on it;
- importers and exporters for CANopenEditor formats (XDD, its EDS and
  Markdown layout, its CANopenNode `OD.c`/`OD.h`) are written from the file
  format, CANopenNode's documentation (Apache-2.0) and sample files, never
  translated from CANopenEditor's or libEDSsharp's C# source (GPL), so they
  stay MIT/Apache;
- if the app ever targets an embedded device, the Slint royalty-free licence
  does not cover that.
