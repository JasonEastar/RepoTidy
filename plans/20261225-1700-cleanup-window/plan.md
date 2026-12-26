# Cleanup window, automatic project discovery

Why: node_modules never showed up because the scan needed a manually chosen folder, and nested submenus are a poor fit for a long, multi-select list.

| # | Phase | Status |
|---|---|---|
| 1 | core: `default_roots(home)`, sizes measured by the caller | done |
| 2 | state: tabs, selection, 6 sizing threads, denied folders | done |
| 3 | window: tabs, rows, select all, one Trash button, rendered to PNG for checking | done |
| 4 | removed cleanup submenu, folder picker, stored roots | done |
| 5 | review, hands-on check of Trash and the privacy prompt | review done and fixed; hands-on check needs the user |

Measured on the real home folder: 5.3 s; 9 node_modules (4.7 GB), 13 build folders (8.6 GB), 9 caches (18.1 GB). Depth 8 and 16 find the same folders.
