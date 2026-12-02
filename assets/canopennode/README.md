# CANopenNode example (test assets)

Copied unchanged from [CANopenNode](https://github.com/CANopenNode/CANopenNode)
at commit `9b8beed8367241e96ac03f916cd5a500bcb2cf23` (`example/`), under
CANopenNode's Apache License 2.0 (`LICENSE`, copied from the same commit):

| File | What |
| --- | --- |
| `DS301_profile.xpd` | CANopenNode's default DS-301 profile |
| `OD.c`, `OD.h` | generated from it by CANopenEditor v4.1 |

The CANopenNode golden test (`crates/canopen-dictator-canopennode/tests/gen_c.rs`)
imports the profile and compares Dictator's `OD.c`/`OD.h` with these. It
covers objects disabled with `CO_disabled` (22 of them) and the stack's
default configuration.
