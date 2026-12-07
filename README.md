<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/icon/banner-dark.png">
    <img src="assets/icon/banner.png" alt="Dictator, CANopen object dictionary editor" width="495">
  </picture>
</p>

# Dictator

[![CI](https://github.com/golovinengineer/canopen-dictator/actions/workflows/ci.yml/badge.svg)](https://github.com/golovinengineer/canopen-dictator/actions/workflows/ci.yml)

A cross-platform CANopen object dictionary editor. You edit the dictionary
in a plain-text project file that stays readable in git diffs. Dictator
imports existing projects from other tools, and from the project file it
generates the C object dictionary for your CANopen stack, EDS, XDD and
Markdown docs.

It runs as a desktop window (Slint) or as a terminal UI (Ratatui) from the
same binary. A small command line handles imports and exports in scripts and
CI.

<p align="center">
  <img src="docs/screenshots/gui.png" alt="Dictator's desktop window with the example project open" width="900">
  <br><em>The desktop window</em>
</p>

<p align="center">
  <img src="docs/screenshots/tui.png" alt="Dictator's terminal UI with the example project open" width="900">
  <br><em>The terminal UI, same binary</em>
</p>

## Why

CANopen tooling is split by stack and by platform. Each C stack comes with
its own editor and its own file format: CanFestival has `objdictedit`
(wxPython), CANopenNode has CANopenEditor (.NET, mainly Windows), and the
commercial tools are Windows-only. EDS is the format everyone shares, but it
isn't pleasant to edit or review. Moving a device between stacks, or
between machines, usually means re-entering the dictionary.

Dictator aims to be one editor for all of them:

- **Cross-platform, one binary.** Written in Rust, with a native window
  (Slint) and a terminal UI (Ratatui). It's developed on macOS, and the same
  code targets Linux and Windows. The command line needs neither front end,
  so it runs on any CI runner or headless box.
- **Many formats in, many out.** Bring in a CANopenEditor XDD, an EDS or a
  CanFestival `.od` or `.dcf`. From one project, generate EDS for integrators,
  Markdown docs, an XDD to take back to CANopenEditor, and the C object
  dictionary for your stack.
- **C library for your stack.** CanFestival-family C is done: Dictator
  targets [co_stack](https://github.com/RoboticsHardwareSolutions/co_stack),
  a CanFestival fork that diverged from CanFestival 3.x, and its output is
  token-identical to that fork's `gen_cfile`, so firmware symbol names don't
  change when you switch (only the callback tables of objects 0x2000–0xBFFF,
  which aren't in the header, get the node name too, and string and domain
  arrays are marked `nonstring` so `-Wextra -Werror` builds pass).
  [CANopenNode](https://github.com/CANopenNode/CANopenNode) v4 `OD.c`/`OD.h`
  is done too, token-identical to CANopenEditor's output, and so is current
  upstream [CanFestival](https://github.com/beremiz/canfestival), reworked
  in 2026 with DCF project files: its `gen_cfile` output, except where that
  isn't valid C.
- **Not tied to one stack.** The same project generates code for each
  supported stack, so a team moving a device from one stack to another can
  build both from one dictionary during the move, instead of maintaining it
  twice. CanFestival and CANopenNode come first; other stacks can follow as
  they appear.
- **A project file made for git.** One `*.objdict` per device, written
  in a stable order with one line per subindex and no timestamps. A change
  shows up in review as exactly the lines it touched.
- **Reproducible builds.** Exporting an unchanged project gives
  byte-identical files, so the C code can be generated in CI instead of
  committed (see [Generating code in CI](#generating-code-in-ci)).

## Formats

| Format | Import | Export | Notes |
| --- | :---: | :---: | --- |
| `*.objdict` (Dictator project) | ✓ | ✓ | the native format, TOML; `*.objdict.toml` opens too |
| CANopenEditor XDD (4.x) | ✓ | ✓ | CANopenEditor's layout; disabled objects kept |
| CanFestival `.od` | ✓ | ✓ | opens in CanFestival 3.x `objdictedit` |
| CanFestival `.dcf` | ✓ | ✓ | opens in current upstream CanFestival `objdictedit` |
| CanFestival C (`.c` + `.h`) | | ✓ | for co_stack or current upstream CanFestival; token-identical to their `gen_cfile`, except where that isn't valid C |
| CANopenNode v4 C (`OD.c` + `OD.h`) | | ✓ | token-identical to CANopenEditor's |
| EDS | ✓ | ✓ | CANopenEditor's layout; `CompactSubObj` arrays are imported expanded |
| DCF (CiA 306) | ✓ | ✓ | CANopenEditor's layout; the EDS with the node id, node name, lowest baud rate and `$NODEID` evaluated as configured values; imported as an EDS, without them |
| Markdown documentation | | ✓ | CANopenEditor's layout |

The project file is TOML under its own extension. To keep TOML highlighting,
add this line to the repository's `.gitattributes` for GitHub:

```
*.objdict linguist-language=TOML
```

and this to the VS Code settings:

```json
"files.associations": { "*.objdict": "toml" }
```

## Installing

### macOS app

With [Homebrew](https://brew.sh):

```sh
brew install --cask golovinengineer/tap/dictator
```

That installs `Dictator.app` into Applications and links its binary as
`dictator`, so the command line and the terminal UI work from a shell too.
`brew upgrade` picks up new releases.

Or by hand: download `Dictator-<version>-macos-universal.dmg` from
[Releases](https://github.com/golovinengineer/canopen-dictator/releases),
open it and drag `Dictator.app` onto the Applications folder next to it
(a `.zip` with the same app is there too). It runs on Apple Silicon
and Intel Macs with macOS 11 or later.

The app is not signed with an Apple Developer ID yet, so macOS blocks the
first start, whichever way you installed it (Homebrew quarantines its
downloads too). Open System Settings → Privacy & Security and click **Open
Anyway**, or clear the quarantine flag once in a terminal:

```sh
xattr -dr com.apple.quarantine /Applications/Dictator.app
```

The binary inside the app is also the command line and the terminal UI.
Homebrew links it for you; after a manual install, choose File → Install
Command Line Tool in the app, or link it into `/usr/local/bin`, which is on
macOS's default `PATH`, by hand:

```sh
sudo mkdir -p /usr/local/bin
sudo ln -sf /Applications/Dictator.app/Contents/MacOS/dictator /usr/local/bin/dictator
```

### Windows

Download `Dictator-<version>-windows-x64-setup.exe` from
[Releases](https://github.com/golovinengineer/canopen-dictator/releases)
and run it. It installs for you alone without admin rights, or for all
users if you choose so, and adds Dictator to the Start menu. Two options,
both on by default: add Dictator to `PATH`, so the `dictator` command works
in a new terminal, and register the CMake package (`dictator cmake install`).
It opens `.objdict` projects on a double click and shows up in Open With for
`.od`, `.dcf`, `.xdd`, `.xdc` and `.eds` files. Running a newer installer upgrades in
place; uninstall it from Settings → Apps.

Or take `Dictator-<version>-windows-x64.zip` and run it from any folder:
`dictator.exe` is the command line and the terminal UI, `dictatorw.exe`
opens the window without a console.

Or with [Scoop](https://scoop.sh), without admin rights:

```powershell
scoop bucket add golovinengineer https://github.com/golovinengineer/scoop-bucket
scoop install dictator
```

That puts `dictator` on `PATH` and Dictator in the Start menu; `scoop update`
picks up new releases. Scoop doesn't register file types; the installer does.

All three run on Windows 10 and 11, x64; Windows 11 on Arm runs them by
emulation.

The files are not signed yet, so SmartScreen may stop the first start with
"Windows protected your PC": click **More info**, then **Run anyway**.

### Linux

Ubuntu 22.04, Debian 12 and newer, on x86-64 (`amd64`) or Arm64 (`arm64`),
from the [APT repository](https://github.com/golovinengineer/apt):

```sh
sudo wget -qO /etc/apt/keyrings/dictator.asc https://golovinengineer.github.io/apt/dictator.asc
sudo tee /etc/apt/sources.list.d/dictator.sources > /dev/null <<'END'
Types: deb
URIs: https://golovinengineer.github.io/apt
Suites: stable
Components: main
Signed-By: /etc/apt/keyrings/dictator.asc
END
sudo apt update && sudo apt install dictator
```

`apt upgrade` then picks up new releases. Or download
`dictator_<version>_amd64.deb` or `dictator_<version>_arm64.deb` from
[Releases](https://github.com/golovinengineer/canopen-dictator/releases)
and install it with apt, which also installs the libraries it needs:

```sh
sudo apt install ./dictator_<version>_amd64.deb
```

That installs `dictator` (the window, the terminal UI and the command line)
and puts Dictator in the app menu. It opens `.objdict` projects on a double
click and shows up in Open With for `.od`, `.dcf`, `.xdd`, `.xdc` and `.eds` files.
It also installs the CMake package system-wide, so `find_package(Dictator)`
works without `dictator cmake install`.

On other distributions, `dictator-<version>-linux-<arch>.tar.gz` holds the
same files in `bin/`, `lib/` and `share/`. Unpack it into a prefix, for
example `~/.local`, and update the file types:

```sh
tar -xzf dictator-<version>-linux-amd64.tar.gz --strip-components=1 -C ~/.local
update-mime-database ~/.local/share/mime
```

The binary needs glibc 2.35 or newer, fontconfig, xkbcommon, Wayland or X11
and EGL or OpenGL.

### With Cargo

With a recent stable Rust toolchain (the crates use edition 2024), install
it from crates.io; the package is `canopen-dictator`, the command it
installs is `dictator`:

```sh
cargo install canopen-dictator
```

Or build it from source:

```sh
git clone https://github.com/golovinengineer/canopen-dictator.git
cd canopen-dictator
cargo install --path .
```

That builds both front ends. For a terminal-only binary without Slint, for
example on a machine you reach over SSH, use:

```sh
cargo install --path . --no-default-features --features tui
```

With `--no-default-features` alone you get just the command line
(`check`, `import` and `export`), which is what a CI job needs.

On Linux, building the window needs fontconfig's development package
(`libfontconfig1-dev`); xkbcommon, Wayland or X11 and the desktop portal are
loaded at run time.

## Quick start

Open the example project that comes with the repository:

```sh
dictator assets/example/example.objdict
```

The example uses every data type all the exporters support, including a
UNICODE_STRING object (0x200D) that CanFestival has no C type for. To try
the C export on it, disable that object first.

Bring in an existing CANopenEditor or CanFestival project:

```sh
dictator import MyDevice.xdd MyDevice.objdict
```

Generate everything the firmware and the integrators need:

```sh
dictator export MyDevice.objdict \
    --c src/ObjDict.c --eds MyDevice.eds --md docs/MyDevice.md
```

You can also open an `.xdd`, `.eds`, `.od` or `.dcf` directly in the editor. Saving
then asks for a new `.objdict` name next to it.

## Window or terminal

```sh
dictator [--gui | --tui] [PROJECT]
```

Dictator picks the front end in this order:

1. `--gui` or `--tui` on the command line;
2. the `DICTATOR_UI` environment variable (`gui` or `tui`);
3. the terminal UI when both stdin and stdout are a terminal, otherwise the
   window.

If you prefer the window even when you start Dictator from a shell, put
`export DICTATOR_UI=gui` in your shell profile.

Both front ends edit the same way. The window shows invalid values with a
red outline. The terminal UI won't accept them and tells you why.

> **macOS:** start `Dictator.app` for the window. Double-clicking the bare
> `dictator` binary in Finder opens it in your terminal app, so you get the
> terminal UI.

### Terminal UI keys

Press `?` in the app for this list.

| Keys | Action |
| --- | --- |
| `↑↓` `j` `k`, `PgUp` `PgDn`, `g` `G` | move in a list or form |
| `Tab` / `Shift-Tab`, `←→` `h` `l` | switch pane |
| `/` | filter objects by name, index or subindex name |
| `Enter` `e` | edit a field, pick a choice, toggle a check box |
| `Space` | toggle a check box |
| `a` | add an object or a subindex |
| `d` `Del` | delete the object or subindex (asks first) |
| `s` `F2` | device and generator settings |
| `N` | fill in CANopenNode count labels and storage groups |
| `Ctrl-S` | save (asks for a file name the first time) |
| `Ctrl-O` / `Ctrl-N` | open a project or import `.xdd` / `.eds` / `.od` / `.dcf` / new project |
| `x` | export CanFestival or CANopenNode C, `.od`, `.dcf`, EDS, DCF (CiA 306), XDD or Markdown |
| `q` `Ctrl-C` | quit (asks about unsaved changes) |

Text fields take readline keys: `Ctrl-A`/`Ctrl-E` to jump to the start or
end, `Ctrl-U`/`Ctrl-K` to clear, `Ctrl-W` to delete a word. File prompts
complete paths with `Tab` and expand `~`.

## Command line

```
dictator export PROJECT [--format FORMAT] [--c FILE.c] [--stack STACK] [--canopennode FILE.c] [--od FILE.od] [--dcf FILE.dcf] [--eds FILE.eds] [--cia-dcf FILE.dcf] [--xdd FILE.xdd] [--md FILE.md] [--prefix NAME] [--readme FILE.md] [--strict] [--check]
dictator check PROJECT [--format FORMAT] [--strict]
dictator import FILE.xdd|FILE.eds|FILE.od|FILE.dcf OUT.objdict [--format FORMAT]
dictator canopennode-defaults PROJECT
dictator cmake install | uninstall | dir
dictator --help
dictator --version
```

`export` writes every requested file in one run. With no output flags, it uses
the project's `[export]` paths, resolved relative to the project file. Explicit
output flags ignore the stored paths. `--c` and
`--canopennode` (CANopenNode v4) write the matching `.h` next to the
`.c`. `--cia-dcf` writes a CiA 306 DCF: the EDS with `[DeviceComissioning]`
(the CanFestival `node_id`, 0 unless set, and `node_name`, the lowest baud
rate) and a
`ParameterValue` for every `DefaultValue`, `$NODEID` evaluated for that node
id. `--xdd` writes a CANopenEditor XDD with every object, disabled ones
marked as such (CanFestival settings, callbacks and save flags have no place
in it); it warns about a DOMAIN's default and an object's ObjFlags, which
the XDD doesn't keep, and an OCTET_STRING without a default, which reads
back as a DOMAIN. `--stack` is the stack `--c` generates for: the project's `[export]` stack, else `co_stack`, the CanFestival fork; or
`canfestival`, current upstream CanFestival; or `canopennode`, the same as
`--canopennode`. `--format` (`toml` for a `.objdict`
project, `xdd` for `.xdd`/`.xdc`/`.xpd`, `od`, `dcf` or `eds`) says what the input
file is, for `export`, `check` and `import`; without it the file extension
decides, and anything not listed opens as a project; a `.dcf` without
`[CanFestival…]` sections is a CiA 306 DCF and opens as `eds`. `--prefix` names the C symbols of that export: it replaces the
project's `node_name`, so the CanFestival names become `NAME_Data`, … (and
the `.od`/`.dcf` gets that node name), and it is the CANopenNode object dictionary
name, so `NAME_RAM`, `NAME_ENTRY_H1000`, … (`OD_RAM`, … without
`--prefix`), for several dictionaries in one firmware (`CO_MULTIPLE_OD`).
The `.dcf` files with CanFestival sections are read by the CanFestival importer, which is stricter than the EDS importer: SubNumber is required and CompactSubObj is unsupported.
Importing a `.od` or `.dcf` can give warnings about what could not be carried over,
and `--canopennode` warns about count labels that differ from
CANopenNode's table of them (`doc/objectDictionary.md`) and about a missing
`NMT`, `EM`, `HB_PROD` or `EM_PROD` object, which its `CANopen.c` needs;
with `--strict` they, and the `--xdd` warnings, make `export` fail without writing anything, so a
build stops on them rather than on the C compiler's `#error`.
`--readme` and `--check` are for generated files that are committed; see
[Committed docs](#committed-docs).
`canopennode-defaults` fills in, where they are empty, the count labels
CANopenNode needs on the standard objects (`NMT` on 0x1000, `RPDO` on
0x1400–0x15FF, …) and the storage groups of its DS301 profile
(`PERSIST_COMM` for communication parameters), rewrites the project and
prints what it set; values already set are kept. A project imported from a
CanFestival `.od`/`.dcf` or an EDS has none of them, so run it once before the
first CANopenNode export. It takes an empty storage group as unset, though
it also means RAM, so on a project imported from CANopenEditor's EDS or XDD
communication objects kept in RAM would move to `PERSIST_COMM`: it is meant
for projects not made in CANopenEditor. In the editor it is File > Fill
In CANopenNode Defaults (`N` in the terminal UI). `check` loads the
project as `export` does and writes nothing: it fails on values that don't
fit their type, and with `--strict` on those warnings too. Problems specific
to one output, such as a type CanFestival C has no equivalent for, show up
only in `export`; `export --check` is what tells whether generated files
are up to date. None of these needs a display or a
terminal. `--version` (also `-V` or `-v`) prints `dictator` and
the version, for checking which binary is on `PATH`.
`cmake` sets up `find_package(Dictator)`; see
[Using with CMake](#using-with-cmake).

## Generating code in CI

Keep only the `*.objdict` in the firmware repository and let the
pipeline produce the C library, the EDS and the docs from it. Every export
of the same project gives the same bytes, so the result is reproducible.
[canopen-dictator-example](https://github.com/golovinengineer/canopen-dictator-example)
is a complete setup to copy: a CMake firmware project whose GitHub Actions
workflow checks the project, builds it and publishes the EDS and docs.

`dictator check PROJECT --strict` gates a pipeline on a correct object
dictionary without generating anything.

**GitHub Actions**: the action in this repository installs the command line
(built with `--no-default-features`, so no GUI or terminal libraries),
caches it, puts `dictator` on `PATH` and runs `dictator cmake install`, so a
CMake build's `find_package(Dictator)` needs no hints (see
[Using with CMake](#using-with-cmake)). Pinned to a release tag it installs
that version; `version: X.Y.Z` picks another (0.2.0 or newer), and any other
ref builds the action's own source. On Linux x86_64 and aarch64 runners,
0.4.0 or newer comes as the release's static binary, checked against its
SHA-256; otherwise the runner's Rust toolchain builds it, which GitHub's
Linux and macOS runners have.

```yaml
name: object dictionary
on: [push, pull_request]

jobs:
  generate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: golovinengineer/canopen-dictator@v0.6.0
      - run: dictator check device.objdict --strict
      - run: |
          dictator export device.objdict \
            --c generated/ObjDict.c --eds generated/device.eds --md generated/device.md
      - uses: actions/upload-artifact@v7
        with:
          name: object-dictionary
          path: generated/
```

**Other CI**: install the same build from crates.io with a Rust toolchain,
cache it on the version, and for a CMake build run `dictator cmake install`
after it. GitLab CI, `.gitlab-ci.yml`:

```yaml
object-dictionary:
  image: rust:latest
  variables:
    DICTATOR_VERSION: "0.6.0"
    CARGO_HOME: $CI_PROJECT_DIR/.cargo
  cache:
    key: dictator-$DICTATOR_VERSION
    paths: [.cargo/bin/]
  script:
    - export PATH="$CARGO_HOME/bin:$PATH"
    - command -v dictator || cargo install canopen-dictator
        --version $DICTATOR_VERSION --locked --no-default-features
    - dictator check device.objdict --strict
    - dictator export device.objdict --md docs/device.md --readme README.md --check
    - dictator export device.objdict
        --c generated/ObjDict.c --eds generated/device.eds --md generated/device.md
  artifacts:
    paths: [generated/]
```

Later jobs can pick up the generated files as artifacts. Attach the EDS
and the Markdown to a release so integrators get files that match the
firmware.

**Without Rust**, on any Linux (Alpine included): each release from 0.4.0 has
`dictator-<version>-cli-linux-x86_64.tar.gz` and `…-aarch64.tar.gz`, the
command line alone, linked statically; put the `dictator` inside on `PATH`
and run `dictator cmake install` for a CMake build.

**If you'd rather commit the generated files**, for example so the firmware
builds without Dictator, add a check that fails when someone edits the
project but forgets to regenerate:

```sh
dictator export device.objdict --c firmware/ObjDict.c --check
```

`--check` generates as usual, writes nothing and fails, listing them, when
any output file (the `.h` next to the `.c` included) would change or is
missing. It works for every output option and for the project's stored
export targets, and needs no git.

### Committed docs

The build directory isn't committed, so a README can't link to docs
generated there. To show the object dictionary on GitHub, commit the
Markdown page and a short block in the README that links to it:

```sh
dictator export device.objdict --md docs/device.md --readme README.md
```

`--readme` (it needs `--md`) writes the block between
`<!-- dictator:begin device.objdict -->` and
`<!-- dictator:end device.objdict -->`, named after the project file, each
on a line of its own, and leaves the rest of the file alone. Without the markers it appends the block,
which can then be moved anywhere; several projects can share a README. The
block has no dates or versions, so an unchanged project gives the same bytes:

```markdown
<!-- dictator:begin device.objdict -->
## Object dictionary

**Example Device** by Example Vendor: 42 objects. See [docs/device.md](docs/device.md).
<!-- dictator:end device.objdict -->
```

CMake's `DOCS` and `README` add a target that runs this export (see
[Using with CMake](#using-with-cmake)). In CI, the same command with
`--check` fails when the committed files are out of date; the GitHub Action
runs it when given `project` and `docs` (and `readme`):

```yaml
      - uses: golovinengineer/canopen-dictator@v0.6.0
        with:
          project: device.objdict
          docs: docs/device.md
          readme: README.md
```

## Using with CMake

`cmake/Dictator.cmake` (CMake 3.20 or newer) generates the object
dictionary as part of the firmware build, so only the project file is
committed:

```cmake
find_package(Dictator 0.6 REQUIRED)  # or include(path/to/Dictator.cmake)
dictator_add_object_dictionary(od
    PROJECT  ${CMAKE_CURRENT_SOURCE_DIR}/device.objdict  # or .xdd / .eds / .od / .dcf
    STACK    co_stack          # or canfestival, canopennode
    LINK     canfestival       # your target that provides the stack's headers
    EDS      device.eds        # optional, built by `od_docs`
    CIA_DCF  device-cia.dcf    # optional, CiA 306, built by `od_docs`
    XDD      device.xdd        # optional, built by `od_docs`
    MARKDOWN device.md         # optional, built by `od_docs`
    DOCS     docs/device.md    # optional, committed, updated by `od_update_docs`
    README   README.md)        # optional, needs DOCS
target_link_libraries(firmware PRIVATE od)
```

`od` is a static library built from `<build>/od/ObjDict.c`; linking it makes
`#include "ObjDict.h"` work and brings the `LINK` targets along. The code is
regenerated only when the project file or the `dictator` binary changes,
always with `--strict`. `EDS`, `CIA_DCF` (`--cia-dcf`), `XDD` and `MARKDOWN` paths are relative to
the current build directory; `cmake --build build --target od_docs` writes
them.
`DOCS` and `README` are the committed docs and README block (see
[Committed docs](#committed-docs)), relative to the current source
directory; `cmake --build build --target od_update_docs` updates them. That
target is never part of a normal build, which shouldn't write into the
source tree.
`FORMAT toml|xdd|od|dcf|eds` (`--format`) says what `PROJECT` is when its
extension doesn't.

`STACK` is `co_stack` (`--c`), `canfestival` (current upstream CanFestival,
`--stack canfestival --c`) or `canopennode` (`--canopennode`). It may be
omitted when a TOML project (`.objdict`, `.objdict.toml`) names a stack in `[export]`.
`STACK canfestival` meant co_stack up to Dictator 0.4. `NAME` is the file name,
`ObjDict` by default, or `OD` for `canopennode`, the name CANopenNode's
`CANopen.c` includes. For `canopennode`, `LINK` your target that provides
CANopenNode's headers and your `CO_driver_target.h`: `OD.c` needs them.

`PREFIX <name>` is the C name prefix (`--prefix`): it replaces the project's
`node_name` for `co_stack` and `canfestival`, and is the object dictionary name (`OD` by
default) for `canopennode`. Two nodes in one firmware can share a project; the
node id is set at run time with `setNodeId`, so nothing else differs. Not with
`canfestival`: like upstream's `gen_cfile`, it leaves the prefix off mapped
variables (0x2000–0xBFFF), so two such nodes clash at link time:

```cmake
dictator_add_object_dictionary(node_a PROJECT device.objdict STACK co_stack
    NAME NodeA PREFIX NodeA LINK canfestival)   # NodeA.h, NodeA_Data
dictator_add_object_dictionary(node_b PROJECT device.objdict STACK co_stack
    NAME NodeB PREFIX NodeB LINK canfestival)   # NodeB.h, NodeB_Data
target_link_libraries(firmware PRIVATE node_a node_b)
```

The module runs `DICTATOR_EXECUTABLE` if set, else `dictator` from `PATH`.
A version given to `find_package` is checked against `dictator --version`;
`STACK co_stack` and `canopennode` need 0.5 or newer, `STACK canfestival`, `CIA_DCF`, `DOCS` and `README` 0.6 or newer.
There are three ways to make the module available:

- **`dictator cmake install`**, once per user, however Dictator was
  installed. It writes the package to `~/Library/Application
  Support/dictator/cmake` on macOS, `%LOCALAPPDATA%\dictator\cmake` on
  Windows and `$XDG_DATA_HOME/dictator/cmake` (by default
  `~/.local/share/dictator/cmake`) elsewhere, and registers it in CMake's user
  package registry (`~/.cmake/packages/Dictator`, on Windows the registry key
  `HKEY_CURRENT_USER\Software\Kitware\CMake\Packages\Dictator`), so a plain
  `find_package(Dictator)` works in any project, without `-D` flags or sudo.
  The installed package runs the binary that installed it, wherever it is
  and whatever is on `PATH`, unless `DICTATOR_EXECUTABLE` is set; run it
  again after moving the binary. A newer binary's `cmake install` replaces
  the files. `dictator cmake uninstall` removes them and the registry
  entry; `dictator cmake dir` prints the directory, for `Dictator_DIR`.
- **`-DDictator_DIR=<checkout>/cmake`**, pointing at this repository's
  `cmake/` directory.
- **Vendoring or `FetchContent`**: copy `cmake/Dictator.cmake` into your
  project, or fetch this repository, and `include()` it.

Dictator runs on the build host, so cross-compiling the firmware makes no
difference. [`tests/cmake/`](tests/cmake/) is a working example.

## The project file

A project holds device information, CanFestival generator settings, optional
export setup and one table per object:

```toml
format = 1

[device]
vendor_name = "Example Vendor"
product_name = "Example Device"
baud_rates = [125, 250, 500, 1000]
rpdo_count = 4
tpdo_count = 4

[canfestival]
node_name = "ExampleDevice"
node_id = 0
node_type = "slave"

[export]
stack = "co_stack"
c = "generated/ObjDict.c"
eds = "generated/Example.eds"

[object.0x1017]
name = "Producer heartbeat time"
kind = "var"
type = "u16"
access = "rw"
default = "1000"

[object.0x1800]
name = "TPDO communication parameter"
kind = "record"
sub = [
  { sub = 0x00, name = "Highest sub-index supported", type = "u8", access = "ro", default = "0x06" },
  { sub = 0x01, name = "COB-ID used by TPDO", type = "u32", access = "rw", default = "$NODEID+0x180" },
  { sub = 0x02, name = "Transmission type", type = "u8", access = "rw", default = "254" },
]
```

- SDO access values are `ro`, `wo`, `rw`, `rwr`, `rww`, `const` and `no` (XDD `noAccess`: present in the dictionary but inaccessible over SDO).
- A VAR keeps its value on the object table.
- An ARRAY or RECORD lists its subindexes in `sub`, with sub 0 written
  explicitly.
- Defaults and limits are strings, so `0x22000508` and `$NODEID+0x180` stay
  as you typed them.
- `[device]` may also set `lss_slave`, `lss_master`, `boot_up_slave` and
  `boot_up_master` (EDS `SimpleBootUpSlave` / `SimpleBootUpMaster`) to
  `true`; an object may set `obj_flags` (EDS `ObjFlags`). They are written
  only when set, and the boot-up flags and `obj_flags` make the file
  format 2, which Dictator 0.5 refuses rather than dropping them.
- `node_name` prefixes the generated C names (`<name>_Data`, …), so the C
  export needs it to be a C identifier.
- `[canfestival] profile` (`DS-401`, `DS-402`, `DS-404`, `DS-406`, `DS-408`,
  `DS-410`, `DS-418` or `DS-419`) and `ds302 = true` make CanFestival's own
  tables define the objects of that device profile and of DS-302. They are
  written only when set, and make the file format 3.
- `[export] stack` is what `c` is generated for: `co_stack`, `canfestival`
  (current upstream CanFestival) or `canopennode`. The other `[export]` keys
  are the stored output paths: `c`, `od`, `dcf` (CanFestival), `eds`,
  `cia_dcf` (CiA 306 DCF), `md` and `xdd`.

The format is documented at the top of
[`crates/canopen-dictator-core/src/project.rs`](crates/canopen-dictator-core/src/project.rs),
and [`assets/example/example.objdict`](assets/example/example.objdict)
uses every feature.

You can edit the file by hand. Dictator rewrites it in its canonical form
on save, but comments are not kept yet.

## CanFestival compatibility

The C generator is a port of CanFestival's `objdictgen`, and it keeps that
tool's naming rules. Two things can be surprising:

- Objects in CanFestival's DS-301 table (0x1000–0x1BFF) take their C names,
  types and access from that table, not from your project. So do the objects
  of a device profile or DS-302, if you turn those on in the settings.
- Sub 0 of an array is the highest subindex present, not the default you
  set.

The [architecture notes](docs/ARCHITECTURE.md#what-canfestival-compatible-means-here)
lists every rule and the few deliberate differences from the Python tool.

The window and terminal UI keep the export setup editable: choose the C stack
in the settings view, and each one-off export remembers its target. In the GUI,
**File → Export Again** (Control+E) regenerates every remembered target. In the
TUI, open the export popup with `x` and press `a` for the same action. After Save As to another directory, relative targets resolve against the new directory; targets stored before the first save stay absolute.

## Status

Dictator is at 0.2, and the main workflow works: import, edit, save and
export in both front ends. The golden tests check each importer and exporter
against files made by the original tools. Planned next:

- a validation panel;
- a PDO mapping editor;
- templates for standard objects;
- undo/redo;
- packaging.

The [issue tracker](https://github.com/golovinengineer/canopen-dictator/issues) tracks all of it.

## Development

```sh
cargo test --workspace                # unit and golden tests
cargo clippy --workspace --all-targets
cargo run -- --gui path/to/project    # the window (a plain `cargo run` in a terminal opens the TUI)
```

| Crate | Contents | Licence |
| --- | --- | --- |
| `canopen-dictator` (repository root) | GUI, terminal UI and command line (the `dictator` binary) | MIT OR Apache-2.0 |
| `crates/canopen-dictator-core` | model, project file, editing session, EDS import, EDS, DCF and Markdown export | MIT OR Apache-2.0 |
| `crates/canopen-dictator-canopennode` | CANopenNode and CANopenEditor formats: XDD import and export, CANopenNode v4 `OD.c`/`OD.h` | MIT OR Apache-2.0 |
| `crates/canopen-dictator-canfestival` | CanFestival C generator, `.od`/`.dcf` import and export, a port of CanFestival `objdictgen` | LGPL-2.1-or-later |

Both front ends drive the same editing session
(`canopen_dictator_core::editor::Editor`). New editing behaviour belongs there, so
the window and the terminal UI both get it.

The golden files in [`assets/example/`](assets/example/README.md) were
produced by CANopenEditor and CanFestival. That README explains how to
regenerate them. [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
records the design decisions and notes on each file format.

Each change is a branch and a pull request into `main`, titled
`area: summary` and labelled, so it shows up in the right section of the
release notes. `main` takes merge commits only, so every commit is kept;
each must build and pass on its own for `git bisect` to work. A fix for an
earlier commit is folded into it: `git commit --fixup <sha>`, then
`git rebase -i --autosquash --keep-base main` and
`git push --force-with-lease`. CI's `Commits` job rejects leftover `fixup!`
and merge commits and tests each earlier commit on macOS.

Between releases `main` is version `X.Y.99`, on the way to `X.(Y+1).0`. A
release is a pull request setting the version to `X.(Y+1).0`, a
`vX.(Y+1).0` tag on `main`, then a pull request setting `X.(Y+1).99`; both
version pull requests are labelled `release`, which keeps them out of the
release notes. Patch releases come from a `release/X.Y` branch.

## Licence

Dictator is licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT](LICENSE-MIT), at your option, **except** `crates/canopen-dictator-canfestival`.
That crate is derived from CanFestival (© Edouard Tisserant, Francis Dupin,
Laurent Bessard) and is licensed under the
[GNU LGPL 2.1 or later](crates/canopen-dictator-canfestival/COPYING).
A `dictator` binary contains both, so whoever distributes one also takes on
the LGPL obligations for that crate: provide its source and allow relinking.
Support for CANopenEditor's formats (XDD, its EDS and Markdown layout, and
its CANopenNode `OD.c`/`OD.h`) is written from the file formats, from
CANopenNode's (Apache-2.0) documentation and from files CANopenEditor
produced, not from CANopenEditor's (GPL) source. `assets/canopennode` holds
files from CANopenNode, under its Apache-2.0 licence, for the tests.

The GUI uses [Slint](https://slint.dev) under the Slint Royalty-free License
2.0. The `AboutSlint` widget in the app's About dialog meets its attribution
condition.

The authors of Dictator place no licence conditions on the files you
generate with it (C, `.od`, `.dcf`, EDS, DCF, XDD, Markdown).
