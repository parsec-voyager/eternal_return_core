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
#   fast   tests/xr_loops.gd        20 s at 16 heights a second, the pilot's fastest (8 to 35 levels a second by the
#                                   map), the frames hidden: the frames with under a fifth of the flight's usual
#                                   pattern, a floor gone flat or black (FAST PASS under 1% of them and the
#                                   median no less than 0.6 of the slow dive's, else FAIL)
#   faster tests/xr_loops.gd        the same at 32, twice the pilot's fastest: what breaks next
#   pilot  tools/flights.sh replay  the pilot's own flights on the map (flights/quest and flights/mac, the two
#                                   newest, the busiest 120 s of each) followed again: frames a second, and how long the floor
#                                   and the frames were behind, beside the flight's own (tools/flight_report.py);
#                                   and again at twice the pilot's speed, every dive, climb and turn of theirs
# The first five fly a test's idea of a flight; the last three are how the pilot flies and past it. Until 11 December
# 2026 there were only the five, none over 3 heights a second, and a floor that was blank in every fast dive of the
# pilot's passed them all.
# <out>/summary.txt is the table; a map's own lines in <out>/<map>/<test>/log.txt. Some four minutes a map, and
# two more a flight of the pilot's.
# A test whose window was brought forward or resized while it ran (main.gd's WATCHED lines) is marked: what it
# passes or fails stands (the pictures read are a small view of their own), its frame rates don't.
#   tools/mac_battery.sh /tmp/mac_battery knot_smooth darb_torus_smooth_frames
here=${0:A:h}
out=${1:?the folder for its output}
shift
mkdir -p $out
maps=("$@")
(( $# )) || maps=(knot_smooth monkey_smooth monkey_triangles_smooth monkey_penrose_smooth darb_torus_frames darb_torus_smooth_frames darb_sphere_frames darb_torus torus_strapwork ico_triangles plane_2x2_strapwork plane_2x2_triangles plane_penrose_frames)
: > $out/summary.txt
say() { print -r -- "$*" | tee -a $out/summary.txt }
say "mac battery $(date '+%Y-%m-%d %H:%M'), maps: ${maps[*]}"
for map in $maps; do
  for t in "order --test=res://tests/floor_order.gd --speed=0.03 --frames=1500" \
           "level --test=res://tests/surface_level.gd --speed=0.05 --frames=1500" \
           "hover --test=res://tests/hover_flicker.gd --hover=15 --quit-after" \
           "loops --test=res://tests/xr_loops.gd --autopilot=70 --dive=0.3 --span=60 --quit-after" \
           "floor --test=res://tests/xr_loops.gd --autopilot=50 --dive=3 --span=30 --quit-after --only=floor" \
           "fast --test=res://tests/xr_loops.gd --autopilot=50 --dive=16 --span=20 --quit-after --only=floor" \
           "faster --test=res://tests/xr_loops.gd --autopilot=50 --dive=32 --span=20 --quit-after --only=floor"; do
    name=${t%% *}; args=${t#* }
    dir=$out/$map/$name
    rm -rf $dir; mkdir -p $dir
    timeout 200 $here/godot_test.sh $dir --resolution 1280x720 -- --map=res://maps/$map.json --window ${=args} --profile=user://test_profile_macbattery.json > /dev/null 2>&1
    log=$dir/log.txt
    case $name in
      order) line=$(grep -E "ORDER [0-9]+ frames|ORDER (PASS|FAIL)" $log | tr '\n' ' ');;
      level) line=$(grep -E "^LEVEL (the surface|the floor|[0-9]+ frames|PASS|FAIL)" $log | tr '\n' ' ');;
      hover) line=$(grep -E "HOVER (the frames|[0-9]+ frames|PASS|FAIL)" $log | tr '\n' ' ');;
      floor) slow=$(grep -oE "XR LOOPS FLAT: .*" $log | sed -nE 's/.*the median ([0-9.]+).*/\1/p')
             line="a fast dive, the floor alone: $(grep -oE 'XR LOOPS STILL: [0-9]+ pops in [0-9]+ frames' $log | sed 's/XR LOOPS STILL: //'), $(grep -oE '[0-9]+ of them at a loop or recenter' $log), the most $(grep -oE 'the most in a frame [0-9.]+' $log | grep -oE '[0-9.]+$') of the picture";;
      fast|faster)
             flat=$(grep -oE "XR LOOPS FLAT: .*" $log | sed 's/XR LOOPS FLAT: //')
             under=$(print -r -- $flat | sed -nE 's/.*, ([0-9]+) with under a fifth.*/\1/p'); of=$(print -r -- $flat | sed -nE 's/^[0-9]+ of ([0-9]+) frames.*/\1/p')
             loops=$(grep -oE "loops [0-9]+, recenters" $log | tail -1 | grep -oE "[0-9]+")
             median=$(print -r -- $flat | sed -nE 's/.*the median ([0-9.]+).*/\1/p')
             # (and against the slow dive's pattern: a floor thin all the way down has no frame under its own median)
             ok=$(( ${under:-0} * 100 <= ${of:-1} && ${median:-0} >= 0.6 * ${slow:-0} ))
             [[ -n $flat ]] && line="${loops:-?} loops in 20 s; $flat; the slow dive's median ${slow:-?} ${(U)name} $( (( ok )) && print PASS || print FAIL)";;
      loops) events=$(grep -c "XR LOOPS event" $log); jumps=$(grep -c "the picture jumped" $log)
             lone=$(grep -cE "XR LOOPS +jump [0-9]+: lone" $log)
             still=$(grep -oE "XR LOOPS STILL: [0-9]+ pops in [0-9]+ frames" $log | sed 's/XR LOOPS STILL: //')
             most=$(grep -oE "the most in a frame [0-9.]+" $log | grep -oE "[0-9.]+$")
             line="$events loop/recenter events, $jumps picture jumps outside them, $lone lone; the view's motion taken out: ${still:-no still view}, the most ${most:--} of the picture";;
    esac
    [[ -z $line ]] && line="NO RESULT ($(grep -m1 -E 'SCRIPT ERROR|ERROR' $log | cut -c1-100))"
    # (a window someone looked at: brought forward or resized, its frame rate isn't the test's own)
    grep -q "^WATCHED" $log && line="$line [WATCHED: $(grep -c '^WATCHED' $log) times, its frame rate is the window's]"
    say "$map $name: $line"
  done
  # The pilot's own flights on this map, followed again
  n=0
  flights=(${here:h}/flights/*/*_$map.jsonl(Nom[1,2]))   # (the two newest; none on a map the pilot hasn't flown)
  for flight in $flights; do
    n=$(( n + 1 ))
    $here/flights.sh replay $flight mac $out/$map/pilot_$n 120 > $out/$map/pilot_$n.txt 2>&1
    say "$map pilot ${flight:t:r}: flown $(grep -m1 'frames a second' $out/$map/pilot_$n.txt | sed 's/^ *//' | cut -c1-230)"
    say "$map pilot ${flight:t:r}: again (its busiest 120 s) $(grep 'frames a second' $out/$map/pilot_$n.txt | sed -n 2p | sed 's/^ *//' | cut -c1-230)"
    $here/flights.sh replay $flight mac $out/$map/pilot2_$n 120 2 > $out/$map/pilot2_$n.txt 2>&1
    say "$map pilot ${flight:t:r}: again at twice the speed $(grep 'frames a second' $out/$map/pilot2_$n.txt | sed -n 2p | sed 's/^ *//' | cut -c1-230)"
  done
done
rm -f "$HOME/Library/Application Support/Godot/app_userdata/Eternal Tide Drone Sim/test_profile_macbattery.json"
say "battery done"
