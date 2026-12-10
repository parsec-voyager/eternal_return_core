#!/bin/zsh
# quest_battery.sh <out folder> [map ...]: the flight tests that run on the Mac, run IN the headset (tools/quest_test.sh
# for each), on each map (default: the smooth and Darb ones, where the user finds bugs easily: the headset's CPU builds
# a floor and frames much more slowly than the Mac's, and what only shows with a build still under way never does on
# the Mac). The user's own profile is copied to a test profile first (their Detail, Clip Start...: the test never
# writes theirs). Per map:
#   order  tests/floor_order.gd     the floor's levels pushed finest nearest, through a dive (ORDER PASS/FAIL)
#   level  tests/surface_level.gd   the map's own surface drawn where the drone's height says (LEVEL PASS/FAIL)
#   hover  tests/hover_flicker.gd   a still drone's picture holds still, and how long the frames' pieces take to come
#   loops  tests/xr_loops.gd        a 60 s autopilot dive: pictures that jump outside a loop or recenter (flicker)
# with the headset's frame rate through each (the VrApi lines; the hover and loops tests draw the view a second time
# offscreen each frame to compare pictures, so their rates are about half of the headset's own). <out>/summary.txt is the table. The headset must be
# unlocked and held (tools/quest_hold.sh on). It's left stopped, its test profile removed.
#   tools/quest_battery.sh /tmp/battery knot_smooth darb_torus_smooth_frames
A=~/Library/Android/sdk/platform-tools/adb
P=org.eternalreturn.flight
here=${0:A:h}
out=${1:?the folder for its output}
shift
mkdir -p $out
maps=("$@")
(( $# )) || maps=(knot_smooth monkey_smooth darb_torus_frames darb_torus_smooth_frames monkey_penrose_smooth)
$A shell "run-as $P cp files/profile.json files/test_profile_battery.json"
: > $out/summary.txt
say() { print -r -- "$*" | tee -a $out/summary.txt }
say "headset battery $(date '+%Y-%m-%d %H:%M'), maps: ${maps[*]}"
fps() {  # the headset's frame rate through a run: mean and least a second (the first 15 s, loading, left out)
  sed -n 's/.*FPS=\([0-9]*\)\/.*/\1/p' $1/vrapi.txt | tail -n +16 | awk 'BEGIN{m=999} {s+=$1; n++; if ($1<m) m=$1} END{ if (n) printf "fps %.0f (least %d)", s/n, m; else printf "fps ?" }'
}
for map in $maps; do
  for t in "order --test=res://tests/floor_order.gd --speed=0.03 --frames=1500|150" \
           "level --test=res://tests/surface_level.gd --speed=0.05 --frames=1500|150" \
           "hover --test=res://tests/hover_flicker.gd --hover=15|180" \
           "loops --test=res://tests/xr_loops.gd --dive --span=60|100"; do
    name=${t%% *}; rest=${t#* }; args=${rest%|*}; limit=${rest#*|}
    dir=$out/$map/$name
    rm -rf $dir
    mkdir -p $out/$map
    $here/quest_test.sh $dir $limit --map=res://maps/$map.json ${=args} --profile=user://test_profile_battery.json > $dir.run 2>&1
    log=$dir/all.txt
    case $name in
      order) line=$(grep -E "ORDER [0-9]+ frames|ORDER (PASS|FAIL)" $log | sed 's/^.*godot *: //' | tr '\n' ' ');;
      level) line=$(grep -E "LEVEL [0-9]+ frames|LEVEL the floor|LEVEL (PASS|FAIL)" $log | sed 's/^.*godot *: //' | tr '\n' ' ');;
      hover) line=$(grep -E "HOVER (the frames|[0-9]+ frames|PASS|FAIL)" $log | sed 's/^.*godot *: //' | tr '\n' ' ');;
      loops) events=$(grep -c "XR LOOPS event" $log); jumps=$(grep -c "the picture jumped" $log)
             lone=$(grep -cE "XR LOOPS +jump [0-9]+: lone" $log)
             line="$events loop/recenter events, $jumps picture jumps outside them, $lone lone (pop-ins?)";;
    esac
    [[ -z $line ]] && line="NO RESULT (timed out, or the app didn't start: $(grep -m1 -E 'SCRIPT ERROR|ERROR' $log | sed 's/^.*godot *: //' | cut -c1-100))"
    say "$map $name: $line | $(fps $dir)"
  done
done
$A shell am force-stop $P
$A shell "run-as $P rm -rf files/test_profile_battery.json files/test_profile_battery_thumbnails"
say "battery done"
