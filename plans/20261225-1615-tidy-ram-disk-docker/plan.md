# RepoTidy v2: forgotten servers, RAM, disk cleanup, Docker, LAN

Created 2026-12-25. Follows `plans/20261225-1520-menu-bar-port-manager`.
Product line: tidy a dev machine per project. Not an Activity Monitor, not a system cleaner.

## Decisions

- Delete = move to Trash (NSFileManager). Reversible; space returns on emptying Trash.
- Scan roots chosen by the user (NSOpenPanel), stored in NSUserDefaults `scanRoots`. No whole-disk scan.
- Disk scan on a worker thread, results over mpsc, pulled by an NSTimer in common run-loop modes that exists only while a scan runs. Idle stays timer-free.
- Artifact = known dir name AND project marker beside it. Bare `dist/`, `build/` excluded.
- Memory list = background processes only (no `.app` bundle binaries), ≥ 300 MB.
- Docker via Engine API over the Unix socket, std only + `serde_json`. Contacted only when a runtime process owns a port.
- Still native NSMenu, no window. Cleanup list capped at 20 project rows.
- Dropped from the idea list: git dirty check before delete. Artifacts are untracked and regenerable, so it adds nothing.

## Phases

| # | Phase | Status |
|---|---|---|
| 1 | core: process (ProcessRef, heavy), docker, netif, disk, cleanup + tests | done |
| 2 | app: menu kit split, main menu (stale icon, stop project, LAN/QR, containers, RAM) | done |
| 3 | app: cleanup state/menu, Trash, folder picker | done |
| 4 | Launch at login (SMAppService), app icon | done, login toggle not exercised |
| 5 | Real-machine dump + numbers | done |
| 6 | Code review round 2, fixes (scan-root validation, stable row ids, bundle skip, lock re-check) | done |
| 7 | Hands-on check of every action in the open menu | needs the user |

## Measured (arm64, macOS 27.0.1)

| Metric | Target | Measured |
|---|---|---|
| Bundle size | < 10 MB | 688 KB (icon 204 KB) |
| Memory (phys_footprint) | < 30 MB | 13 MB before first menu open |
| Idle CPU | ~0 % | 0.009 % of one core, 0.20 wakeups/s |
| Ports + RAM scan + menu build | < 50 ms | 25–30 ms, 33 ports, Docker socket included |
| Disk scan, one root + tool caches | report | 16.7 s, 18 items, 26.9 GB |

## Not verified

- Anything requiring a click: Trash, stop container, QR alert, folder picker, login item, live update of the open cleanup menu.
- Memory after menus have been opened.
