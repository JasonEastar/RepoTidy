#!/bin/bash
# Measures the running RepoTidy.app: bundle size, memory, idle CPU, scan time.
# Usage: scripts/measure.sh [idle-seconds]   (default 30)
set -euo pipefail
cd "$(dirname "$0")/.."

APP=release/RepoTidy.app
BIN="$APP/Contents/MacOS/RepoTidy"
SECONDS_IDLE=${1:-30}

[ -x "$BIN" ] || { echo "Run scripts/bundle.sh first" >&2; exit 1; }
PID=$(pgrep -f "$BIN" | head -1 || true)
[ -n "$PID" ] || { echo "RepoTidy is not running: open $APP" >&2; exit 1; }

echo "== Size"
echo "bundle:  $(du -sh "$APP" | cut -f1)  ($(du -sk "$APP" | cut -f1) KB)"
echo "binary:  $(stat -f%z "$BIN") bytes"

echo "== Memory (pid $PID)"
echo "rss:        $(( $(ps -o rss= -p "$PID") / 1024 )) MB"
# phys_footprint is what Activity Monitor reports as "Memory".
footprint -p "$PID" 2>/dev/null | grep -i "phys_footprint:" | sed 's/^ *//' || echo "footprint: unavailable"

echo "== Idle CPU over ${SECONDS_IDLE}s (menu closed)"
cpu_ns() { /usr/bin/python3 - "$PID" <<'EOF'
import ctypes, sys
class RUsage(ctypes.Structure):
    _fields_ = [("uuid", ctypes.c_uint8 * 16), ("user", ctypes.c_uint64), ("system", ctypes.c_uint64),
                ("pkg_idle_wkups", ctypes.c_uint64), ("interrupt_wkups", ctypes.c_uint64), ("rest", ctypes.c_uint64 * 40)]
lib = ctypes.CDLL("/usr/lib/libproc.dylib")
usage = RUsage()
lib.proc_pid_rusage(int(sys.argv[1]), 4, ctypes.byref(usage))
tb = (ctypes.c_uint32 * 2)(); ctypes.CDLL("/usr/lib/libSystem.dylib").mach_timebase_info(tb)
print((usage.user + usage.system) * tb[0] // tb[1], usage.pkg_idle_wkups + usage.interrupt_wkups)
EOF
}
read -r NS1 WK1 < <(cpu_ns)
sleep "$SECONDS_IDLE"
read -r NS2 WK2 < <(cpu_ns)
/usr/bin/python3 -c "
ns, wk, s = $NS2 - $NS1, $WK2 - $WK1, $SECONDS_IDLE
print(f'cpu time:  {ns / 1e6:.2f} ms  ->  {ns / 1e9 / s * 100:.4f} % of one core')
print(f'wakeups:   {wk}  ({wk / s:.2f}/s)')"

echo "== Scan + menu build (fresh process)"
"$BIN" --dump-menu | tail -1
