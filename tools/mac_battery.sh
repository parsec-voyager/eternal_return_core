#!/bin/zsh
# mac_battery.sh <out folder> [map ...]: the headset battery's flight tests (tools/quest_battery.sh) run on the Mac,
# on every smooth and Darb map by default, so a change is tried on all of them and not only the map being touched
# (the floor not keeping up with a dive on darb_torus_smooth_frames went unseen for weeks because no test ran there).
# Per map, windowed and kept out of the way (tools/godot_test.sh):
#   order  tests/floor_order.gd     the floor's levels pushed finest nearest, through a dive (ORDER PASS/FAIL)
#   level  tests/surface_level.gd   the map's own surface drawn where the drone's height says (LEVEL PASS/FAIL)
#   hover  tests/hover_flicker.gd   a still drone's picture holds still, and how long the frames' pieces take to come
#   loops  tests/xr_loops.gd        a 60 s autopilot dive: pictures that jump outside a loop or recenter
#                                   and pops (the map changing over 1% of the picture in a frame, its still view)
#   floor  tests/xr_loops.gd        a 30 s dive at 3 heights a second, the frames hidden: the floor's own pops (a coarse
#                                   level's bars over a finer one's design: the levels' order in depth)
# <out>/summary.txt is the table; a map's own lines in <out>/<map>/<test>/log.txt. About two minutes a map.
#   tools/mac_battery.sh /tmp/mac_battery knot_smooth darb_torus_smooth_frames
here=${0:A:h}
out=${1:?the folder for its output}
shift
mkdir -p $out
maps=("$@")
(( $# )) || maps=(knot_smooth monkey_smooth monkey_triangles_smooth monkey_penrose_smooth darb_torus_frames darb_torus_smooth_frames darb_sphere_frames darb_torus)
: > $out/summary.txt
say() { print -r -- "$*" | tee -a $out/summary.txt }
say "mac battery $(date '+%Y-%m-%d %H:%M'), maps: ${maps[*]}"
for map in $maps; do
  for t in "order --test=res://tests/floor_order.gd --speed=0.03 --frames=1500" \
           "level --test=res://tests/surface_level.gd --speed=0.05 --frames=1500" \
           "hover --test=res://tests/hover_flicker.gd --hover=15 --quit-after" \
           "loops --test=res://tests/xr_loops.gd --autopilot=70 --dive=0.3 --span=60 --quit-after" \
           "floor --test=res://tests/xr_loops.gd --autopilot=50 --dive=3 --span=30 --quit-after --only=floor"; do
    name=${t%% *}; args=${t#* }
    dir=$out/$map/$name
    rm -rf $dir; mkdir -p $dir
    timeout 400 $here/godot_test.sh $dir --resolution 1280x720 -- --map=res://maps/$map.json --window ${=args} --profile=user://test_profile_macbattery.json > /dev/null 2>&1
    log=$dir/log.txt
    case $name in
      order) line=$(grep -E "ORDER [0-9]+ frames|ORDER (PASS|FAIL)" $log | tr '\n' ' ');;
      level) line=$(grep -E "^LEVEL (the surface|the floor|[0-9]+ frames|PASS|FAIL)" $log | tr '\n' ' ');;
      hover) line=$(grep -E "HOVER (the frames|[0-9]+ frames|PASS|FAIL)" $log | tr '\n' ' ');;
      floor) line="a fast dive, the floor alone: $(grep -oE 'XR LOOPS STILL: [0-9]+ pops in [0-9]+ frames' $log | sed 's/XR LOOPS STILL: //'), $(grep -oE '[0-9]+ of them at a loop or recenter' $log), the most $(grep -oE 'the most in a frame [0-9.]+' $log | grep -oE '[0-9.]+$') of the picture";;
      loops) events=$(grep -c "XR LOOPS event" $log); jumps=$(grep -c "the picture jumped" $log)
             lone=$(grep -cE "XR LOOPS +jump [0-9]+: lone" $log)
             still=$(grep -oE "XR LOOPS STILL: [0-9]+ pops in [0-9]+ frames" $log | sed 's/XR LOOPS STILL: //')
             most=$(grep -oE "the most in a frame [0-9.]+" $log | grep -oE "[0-9.]+$")
             line="$events loop/recenter events, $jumps picture jumps outside them, $lone lone; the view's motion taken out: ${still:-no still view}, the most ${most:--} of the picture";;
    esac
    [[ -z $line ]] && line="NO RESULT ($(grep -m1 -E 'SCRIPT ERROR|ERROR' $log | cut -c1-100))"
    say "$map $name: $line"
  done
done
rm -f "$HOME/Library/Application Support/Godot/app_userdata/Eternal Tide Drone Sim/test_profile_macbattery.json"
say "battery done"
