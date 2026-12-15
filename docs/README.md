# Docs

Documentation for the Rust rewrite of Sucrose (`develop-rust`).

| File | What it is |
|---|---|
| `ROADMAP.md` | Pointer: the roadmap, current state and requirements live in `.planning/` (GSD). Start at `.planning/STATE.md` to know what is next. |
| `MEASUREMENTS.md` | RAM/CPU measurements of release builds, compared with the C# app. |
| `ARCHITECTURE.md` | Target processes, crates, traits, data flow. |
| `DECISIONS.md` | Decision log (Accepted / Proposed) and open questions. |
| `RELEASE.md` | How a release is built, signed (SignPath) and checked; the two artifact configurations. |
| `FEATURES.md` | Parity checklist: every C# feature, per-OS support, status. |
| `PORTING.md` | How to port a feature; NuGet → crate mapping; Skylark types in use. |
| `GPUI.md` | UI framework notes and gotchas. |
| `legacy/` | Detailed behavior of the C# app (reference for porting). |

When the rewrite reaches parity (M7) these files are rewritten to describe the finished project.
