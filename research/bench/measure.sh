#!/bin/bash
# usage: measure.sh <label> <window-title-regex> <cmd...>
# Prints: startup ms (until a window with the title is mapped), PSS MB of the process tree at 3s and 15s, CPU% idle over 10s.
label=$1; title=$2; shift 2
tree() { local p=$1; echo $p; for c in $(pgrep -P $p); do tree $c; done; }
# WebKit children are spawned by the app; pick them by parent chain
pss() { local t=0; for p in $(tree $1); do v=$(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup 2>/dev/null); t=$((t+${v:-0})); done; echo $((t/1024)); }
ticks() { local t=0; for p in $(tree $1); do v=$(awk '{print $14+$15}' /proc/$p/stat 2>/dev/null); t=$((t+${v:-0})); done; echo $t; }
t0=$(date +%s%N)
"$@" >/dev/null 2>&1 & pid=$!
for i in $(seq 1 300); do wmctrl -l -p | grep -E "$title" | grep -q . && break; sleep 0.05; done
t1=$(date +%s%N)
sleep 3; p3=$(pss $pid); n=$(tree $pid | wc -l)
sleep 2; a=$(ticks $pid); sleep 10; b=$(ticks $pid)
p15=$(pss $pid)
cpu=$(echo "scale=1; ($b-$a)*100/1000" | bc)   # 100 ticks/s over 10 s -> % of one core
echo "$label startup_ms=$(( (t1-t0)/1000000 )) procs=$n pss3s_MB=$p3 pss15s_MB=$p15 idle_cpu_pct=$cpu"
kill $pid 2>/dev/null; sleep 1; pkill -P $pid 2>/dev/null; kill -9 $pid 2>/dev/null
