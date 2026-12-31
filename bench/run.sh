#!/usr/bin/env bash
# Benchmark harness for the scenarios of docs/benchmark-methodology.md.
#
#   bench/run.sh [--profile dev|release|lean] [--runs N] [--idle S]
#                [--frames K] [--no-build] [scenario ...]
#
# Scenarios (routes of bench/scenarios): empty counter list1k list10k theme text
# virtual100k.
# Default: all, profile dev, 10 runs, 10 s idle, 300 frames.
#
# Per run, windowed (X11 needed: $DISPLAY):
#   wall time from spawn to the first painted frame (RUSTX_FRAME_LOG line),
#   CPU at that moment, CPU and context switches over the idle interval,
#   frames painted while idle, threads, RSS/PSS/USS and the rest of
#   /proc/<pid>/smaps_rollup and status.
# Per scenario, headless (RUSTX_HEADLESS): K samples of one `bench 1 <sel>`
#   frame after 30 warm-up frames, for p50/p95/p99/max.
#
# Writes bench/results/<date>-<profile>-<cpu>/: env.txt, runs.csv,
# frames.csv, summary.csv. Nothing is estimated: a value that could not be
# read is left empty.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(pwd)

profile=dev
runs=10
idle=10
frames=300
build=1
scenarios=()
while [ $# -gt 0 ]; do
  case $1 in
    --profile) profile=$2; shift 2 ;;
    --runs) runs=$2; shift 2 ;;
    --idle) idle=$2; shift 2 ;;
    --frames) frames=$2; shift 2 ;;
    --no-build) build=0; shift ;;
    -h|--help) sed -n '2,22p' "$0"; exit 0 ;;
    *) scenarios+=("$1"); shift ;;
  esac
done
[ ${#scenarios[@]} -eq 0 ] && scenarios=(empty counter list1k list10k theme text virtual100k)

route_of() { case $1 in empty) echo / ;; *) echo "/$1" ;; esac; }
# What one benchmarked frame clicks: the scenario's one update.
click_of() {
  case $1 in
    counter) echo '#add' ;;
    list1k|list10k|text) echo '#bump' ;;
    theme) echo '#toggle' ;;
    *) echo '' ;;
  esac
}

export CARGO_TARGET_DIR="$root/target"
case $profile in
  dev) dir=debug ;;
  *) dir=$profile ;;
esac
bin="$CARGO_TARGET_DIR/$dir/rustx-bench-scenarios"
if [ $build -eq 1 ]; then
  (cd bench/scenarios && cargo build --profile "$profile")
fi
[ -x "$bin" ] || { echo "no $bin: build it first" >&2; exit 1; }

cpu=$(lscpu | sed -n 's/^Model name:\s*//p' | head -1)
slug=$(echo "$cpu" | tr -c 'A-Za-z0-9\n' '-' | tr -s '-' | sed 's/-$//' | cut -c1-40)
out="bench/results/$(date +%F)-$profile-$slug"
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# ---- environment -----------------------------------------------------------
{
  echo "date: $(date -Iseconds)"
  echo "command: bench/run.sh --profile $profile --runs $runs --idle $idle --frames $frames ${scenarios[*]}"
  echo "cpu: $cpu"
  echo "cores: $(nproc)"
  echo "governor: $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null || echo unknown)"
  echo "ram: $(free -m | awk '/^Mem:/ {print $2 " MiB"}')"
  echo "gpu: $(lspci 2>/dev/null | grep -iE 'vga|3d|display' | sed 's/^[^ ]* //' | paste -sd ';' || echo unknown)"
  echo "opengl: $(glxinfo -B 2>/dev/null | grep -E 'OpenGL renderer|OpenGL core profile version' | sed 's/^\s*//' | paste -sd ';' || echo unknown)"
  echo "paint path: CPU (native-core: vello_cpu into softbuffer); GPU not used"
  echo "kernel: $(uname -sr)"
  echo "os: $(. /etc/os-release 2>/dev/null; echo "${PRETTY_NAME:-unknown}")"
  echo "session: ${XDG_SESSION_TYPE:-unknown} DISPLAY=${DISPLAY:-none} WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-none}"
  wm_id=$(xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | awk '{print $NF}')
  echo "window manager: $( [ -n "${wm_id:-}" ] && xprop -id "$wm_id" _NET_WM_NAME 2>/dev/null | cut -d'"' -f2 || echo unknown)"
  echo "refresh rate: $(xrandr 2>/dev/null | grep -E '\*' | awk '{for(i=2;i<=NF;i++) if ($i ~ /\*/) print $1 " @ " $i}' | paste -sd ';' || echo unknown)"
  echo "Xft.dpi: $(xrdb -query 2>/dev/null | sed -n 's/^Xft.dpi:\s*//p' || true)"
  echo "requested window size: 800x600 (RUSTX_BENCH_SIZE); actual: see runs.csv"
  echo "commit at run time: $(git rev-parse HEAD)"
  if [ $build -eq 1 ]; then
    echo "built by this run from that commit; uncommitted files under crates/ and vendor/: $(git status --porcelain -- crates vendor | wc -l)"
    git status --porcelain -- crates vendor | sed 's/^/  /'
  else
    echo "--no-build: binary built earlier ($(date -r "$bin" -Iseconds)); the tree it was built from is not recorded here"
  fi
  echo "bench/scenarios/Cargo.lock sha256: $(sha256sum bench/scenarios/Cargo.lock | cut -d' ' -f1)"
  echo "rustc: $(rustc -V)"
  echo "features: rustx-app default-features = false, native-core"
  echo "profile: $profile"
  echo "binary: $bin"
  echo "load average before: $(cut -d' ' -f1-3 /proc/loadavg)"
  echo "other processes: not controlled; top CPU users before the run:"
  ps -eo pcpu,comm --sort=-pcpu | sed -n '2,6p' | sed 's/^/  /'
  echo "cold/warm: warm (no cache drop); first run of each scenario discarded"
  echo "cursor and focus during idle: not controlled (the new window usually takes focus)"
  echo "QuickJS cache: not used (no js feature)"
} > "$out/env.txt"

size=$(stat -c %s "$bin")
strip -o "$tmp/stripped" "$bin" 2>/dev/null && stripped=$(stat -c %s "$tmp/stripped") || stripped=
rm -f "$tmp/stripped"
echo "binary size: $size bytes; stripped copy: ${stripped:-n/a} bytes" >> "$out/env.txt"

# ---- helpers ---------------------------------------------------------------
# CPU time of every live thread, nanoseconds (schedstat field 1).
cpu_ns() { cat /proc/"$1"/task/*/schedstat 2>/dev/null | awk '{s+=$1} END {print s+0}'; }
# utime + stime of the process (live and exited threads), clock ticks.
cpu_ticks() { awk '{print $14 + $15}' /proc/"$1"/stat; }
ctx() { cat /proc/"$1"/task/*/status 2>/dev/null | awk '/^voluntary_ctxt_switches/ {v+=$2} /^nonvoluntary_ctxt_switches/ {n+=$2} END {print v+0 "," n+0}'; }
field() { awk -v k="$2:" '$1 == k {print $2}' "$1"; }
now_ns() { date +%s%N; }

runs_csv="$out/runs.csv"
echo "scenario,run,discarded,first_frame_ms,cpu_at_first_frame_ms,cpu_ticks_at_first_frame,idle_s,idle_cpu_ms,idle_cpu_ticks,idle_ctx_voluntary,idle_ctx_involuntary,idle_frames,threads,vmrss_kb,pss_kb,uss_kb,rss_anon_kb,rss_file_kb,rss_shmem_kb,vmhwm_kb,window" > "$runs_csv"
frames_csv="$out/frames.csv"
echo "scenario,sample,frame_ms,style_layout_ms" > "$frames_csv"

tick_ms=$((1000 / $(getconf CLK_TCK)))

# ---- windowed runs ---------------------------------------------------------
if [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
  for s in "${scenarios[@]}"; do
    route=$(route_of "$s")
    for r in $(seq 0 "$runs"); do
      log="$tmp/$s-$r.log"
      : > "$log"
      t0=$(now_ns)
      RUSTX_FRAME_LOG=1 RUSTX_BENCH_ROUTE="$route" RUSTX_BENCH_SIZE=800x600 \
        "$bin" 2> >(while IFS= read -r line; do echo "$(date +%s%N) $line"; done > "$log") &
      pid=$!
      first=
      for _ in $(seq 1 6000); do
        first=$(grep -m1 ' rustx-native frame: ' "$log" | cut -d' ' -f1 || true)
        [ -n "$first" ] && break
        sleep 0.005
      done
      if [ -z "$first" ]; then
        echo "$s run $r: no frame in 30 s" >&2
        kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true
        continue
      fi
      cpu_first=$(cpu_ns "$pid"); ticks_first=$(cpu_ticks "$pid")
      first_ms=$(( (first - t0) / 1000 ))
      # Let start-up settle, then measure the idle interval.
      sleep 2
      c0=$(cpu_ns "$pid"); k0=$(cpu_ticks "$pid"); x0=$(ctx "$pid"); f0=$(grep -c ' rustx-native frame: ' "$log" || true)
      sleep "$idle"
      c1=$(cpu_ns "$pid"); k1=$(cpu_ticks "$pid"); x1=$(ctx "$pid"); f1=$(grep -c ' rustx-native frame: ' "$log" || true)
      cat /proc/"$pid"/status > "$tmp/status"
      cat /proc/"$pid"/smaps_rollup > "$tmp/rollup"
      win=$(xwininfo -name rustx-bench 2>/dev/null | awk '/Width:/ {w=$2} /Height:/ {h=$2} END {if (w) print w "x" h}')
      kill "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      uss=$(( $(field "$tmp/rollup" Private_Clean) + $(field "$tmp/rollup" Private_Dirty) ))
      printf '%s,%d,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s\n' \
        "$s" "$r" "$([ "$r" -eq 0 ] && echo yes || echo no)" \
        "$(awk -v v="$first_ms" 'BEGIN {printf "%.1f", v / 1000}')" \
        "$(awk -v v="$cpu_first" 'BEGIN {printf "%.1f", v / 1e6}')" "$ticks_first" \
        "$idle" "$(awk -v a="$c0" -v b="$c1" 'BEGIN {printf "%.3f", (b - a) / 1e6}')" "$((k1 - k0))" \
        "$(( ${x1%,*} - ${x0%,*} ))" "$(( ${x1#*,} - ${x0#*,} ))" "$((f1 - f0))" \
        "$(field "$tmp/status" Threads)" "$(field "$tmp/status" VmRSS)" "$(field "$tmp/rollup" Pss)" "$uss" \
        "$(field "$tmp/status" RssAnon)" "$(field "$tmp/status" RssFile)" "$(field "$tmp/status" RssShmem)" \
        "$(field "$tmp/status" VmHWM)" "$win" >> "$runs_csv"
      echo "$s run $r: first frame $first_ms µs, idle CPU $(( (c1 - c0) / 1000 )) µs"
    done
  done
else
  echo "no display: windowed runs skipped" | tee -a "$out/env.txt"
fi
echo "clock tick: $tick_ms ms (cpu_ticks columns)" >> "$out/env.txt"

# ---- headless frame times --------------------------------------------------
for s in "${scenarios[@]}"; do
  route=$(route_of "$s")
  sel=$(click_of "$s")
  script="go $route; frames 30"
  for _ in $(seq 1 "$frames"); do script="$script; bench 1 $sel"; done
  RUSTX_HEADLESS="$script" RUSTX_HEADLESS_SIZE=800x600 "$bin" > "$tmp/h.log" 2>&1 || {
    echo "$s: headless run failed" >&2; tail -5 "$tmp/h.log" >&2; continue; }
  grep -o 'median [0-9.]* ms (script, style and layout [0-9.]* ms' "$tmp/h.log" |
    awk -v s="$s" '{print s "," NR "," $2 "," $8}' >> "$frames_csv"
done

# ---- summary: median, quartiles, min, max of the kept runs -----------------
summary="$out/summary.csv"
# median, q1, q3 by nearest rank; for frame_ms_p95/p99 the value is in `median`.
echo "scenario,metric,n,median,q1,q3,min,max" > "$summary"
pct() { # sorted values in file $1, percentile $2 (nearest rank)
  awk -v p="$2" '{v[NR] = $1} END {if (NR == 0) exit; i = int(p / 100 * NR + 0.999999); if (i < 1) i = 1; if (i > NR) i = NR; print v[i]}' "$1"
}
summarise() { # scenario metric values-file
  sort -g "$3" -o "$3"
  local n; n=$(wc -l < "$3")
  [ "$n" -eq 0 ] && return
  echo "$1,$2,$n,$(pct "$3" 50),$(pct "$3" 25),$(pct "$3" 75),$(head -1 "$3"),$(tail -1 "$3")" >> "$summary"
}
cols=$(head -1 "$runs_csv" | tr ',' '\n')
for s in "${scenarios[@]}"; do
  i=0
  for c in $cols; do
    i=$((i + 1))
    case $c in scenario|run|discarded|idle_s|window) continue ;; esac
    awk -F, -v s="$s" -v i="$i" '$1 == s && $3 == "no" && $i != "" {print $i}' "$runs_csv" > "$tmp/v"
    summarise "$s" "$c" "$tmp/v"
  done
  awk -F, -v s="$s" '$1 == s {print $3}' "$frames_csv" > "$tmp/v"
  summarise "$s" frame_ms "$tmp/v"
  if [ -s "$tmp/v" ]; then
    n=$(wc -l < "$tmp/v")
    echo "$s,frame_ms_p95,$n,$(pct "$tmp/v" 95),,,," >> "$summary"
    echo "$s,frame_ms_p99,$n,$(pct "$tmp/v" 99),,,," >> "$summary"
  fi
done
echo "binary,size_bytes,1,$size,,,," >> "$summary"
if [ -n "$stripped" ]; then echo "binary,stripped_size_bytes,1,$stripped,,,," >> "$summary"; fi
echo "results in $out"
