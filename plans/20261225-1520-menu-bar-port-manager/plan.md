# RepoTidy v1: menu bar port manager

Created 2026-12-25. Goal: lightest possible native macOS menu bar app listing dev servers, open/kill.

## Decisions

- AppKit direct via `objc2` + `objc2-app-kit`. Dropped `tray-icon` + `muda`: fewer deps, and muda cannot do attributed titles, subtitles, tinted symbols.
- Native NSMenu, no custom views. Row = attributed title (tabular port) + subtitle + SF Symbol.
- libproc through `libc` crate; `socket_fdinfo` read by SDK-measured offsets (not in `libc`).
- Scan only in `menuNeedsUpdate:`. No timers.
- UI strings Vietnamese, all in `crates/app/src/strings.rs`.

## Phases

| # | Phase | Status |
|---|---|---|
| 1 | Toolchain, git init, workspace | done |
| 2 | `repotidy-core`: sys, scan, project, guard, kill, format + tests | done |
| 3 | App: status item, menu builder, actions, confirm dialogs | done |
| 4 | Real-machine run → dev-server classifier (`classify.rs`) | done |
| 5 | Bundle + measure scripts, numbers | done |
| 6 | Code review, fixes | in progress |
| 7 | Visual check of the open menu | blocked: needs Accessibility + Screen Recording for the agent, or the user's eyes |
| 8 | Rewrite `docs/*` for RepoTidy (currently ClaudeKit boilerplate) | waiting on user decision |

## Targets vs measured (arm64, macOS 27.0.1)

| Metric | Target | Measured |
|---|---|---|
| Bundle size | < 10 MB | 372 KB |
| Memory (phys_footprint) | < 30 MB | 13 MB before first menu open |
| Idle CPU | ~0 % | 0.009 % of one core, 0.2 wakeups/s |
| Scan + menu build | < 50 ms | ~13 ms for 50 ports |

## Later

- Dependency-folder cleanup module in core.
- App icon, launch at login, notarization.
