#!/bin/zsh
# godot_test.sh <out folder> [Godot's own options] -- <the flight's arguments>: a test flight of the Godot project that
# stays out of the way of whoever is at the Mac. Launched without being brought forward (`open -g`), and since Godot
# brings itself forward as it starts all the same, a test (`--test=` among its arguments) hides the application (the
# extension's window.rs, main.gd's _ready()): its window is in front for a moment at most, and is seen again only by
# switching to Godot. Hidden, it's drawn and timed as a shown one (main.gd). `--show` among the flight's arguments
# leaves the window up, to watch a test.
# Waits for the flight to end; its output is <out>/log.txt (its errors after its prints), and --out=<out> is given to
# the flight.
#   tools/godot_test.sh /tmp/out -- --map=res://maps/torus_strapwork.json --test=res://tests/dive_cost.gd --autopilot=10
#   tools/godot_test.sh /tmp/out --rendering-method mobile -- --map=... --test=...
# GODOT_APP: the app (default /Applications/Godot.app); GODOT_PROJECT: the project (default this checkout's godot/).
set -u
out=${1:?the folder for its output}
shift
mkdir -p "$out"
out=${out:A}
app=${GODOT_APP:-/Applications/Godot.app}
project=${GODOT_PROJECT:-${0:A:h:h}/godot}
own=()
while (( $# )) && [[ $1 != -- ]]; do
    own+=("$1")
    shift
done
(( $# )) && shift
# (open adds to the files it is given: a folder used again kept the last flight's output above this one's)
rm -f "$out/log.txt" "$out/errors.txt"
# Stopped (a `timeout` around this script, Ctrl-C), the flight is stopped too: Godot is LaunchServices' child, not in
# this script's process group, so a signal to the group reaches only open and this shell, and a test that never quit
# (a script error, a hang) went on hidden, on the GPU, under every later test's numbers. Found by its --out= (the
# last of its arguments, this flight's own folder). open runs in the background so the trap runs at once, not after it.
trap 'pkill -f -- "--out=$out\$"; exit 143' TERM INT HUP
# (RUST_BACKTRACE handed to the app if it's set: open gives it no environment of this shell's)
envs=()
[[ -n ${RUST_BACKTRACE:-} ]] && envs=(--env RUST_BACKTRACE=$RUST_BACKTRACE)
open -g -n -W -a "$app" "${envs[@]}" --stdout "$out/log.txt" --stderr "$out/errors.txt" --args --path "$project" "${own[@]}" -- "$@" --out="$out" &
wait $!
code=$?
[[ -s $out/errors.txt ]] && cat "$out/errors.txt" >> "$out/log.txt"
rm -f "$out/errors.txt"
exit $code
