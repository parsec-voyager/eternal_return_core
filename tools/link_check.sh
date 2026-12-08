#!/bin/zsh
# link_check.sh <map> <out> [<the pilot's own arguments>...]: the link between a pilot and a spectator (godot/link.gd),
# two windows of this Mac, both kept out of the way (tools/godot_test.sh). The spectator starts first, on the app's
# own first map; the pilot then flies <map> on the autopilot for 20 s (--dive=0.5), sending its states (--send-state:
# to the spectator it hears announce itself, and down the cable's stream, which on one machine is the spectator's
# own port: every state then arrives twice, one of them late) and writing them down (--record-state). The spectator's
# end is tests/link_check.gd: it must load the pilot's map, follow to the pilot's end, and its last state must be one
# of the pilot's last (with LINK_DROP, default 0.2, that share of the packets is left unsent: the very last may be).
# LINK_RAW=1: the spectator shows the states as they come (no smoothing), to compare; LINK_PILOT: Godot's own options
# for the pilot (--max-fps 72: a headset's rate). LINK_VIEWS=1: the spectator shows each of its views in turn, a picture of each in <out>/spectator. LINK_HUD=1: with the spectators' HUD on.
#   tools/link_check.sh torus_strapwork /tmp/link/torus
set -u
here=${0:A:h}
map=$1
out=${2:A}
shift 2
[[ $map == res://* ]] || map=res://maps/$map
[[ $map == *.json ]] || map=$map.json
mkdir -p $out/spectator $out/pilot
$here/godot_test.sh $out/spectator --resolution 1280x720 -- --spectator --window --test=res://tests/link_check.gd \
  --profile=user://test_profile_link.json \
  ${LINK_VIEWS:+--views} ${LINK_RAW:+--link-raw} ${LINK_HUD:+--hud} &
sleep 5
$here/godot_test.sh $out/pilot --resolution 1280x720 ${=LINK_PILOT:-} -- --map=$map --window --autopilot=20 --dive=0.5 --send-state \
  --link-drop=${LINK_DROP:-0.2} --record-state=$out/flight.jsonl --test=res://tests/draw_counts.gd --profile=user://test_profile_link.json "$@" \
  > /dev/null &
# (the spectator quits by itself once the pilot has gone quiet; past the limit its own Godot is killed)
for i in {1..75}; do
  sleep 2
  grep -qE "LINK (PASS|FAIL)" $out/spectator/log.txt 2>/dev/null && break
done
pkill -f "test=res://tests/link_check.gd" 2>/dev/null
pkill -f "record-state=$out/flight.jsonl" 2>/dev/null
wait 2>/dev/null
grep -E "^LINK|^link:|ERROR" $out/spectator/log.txt | tail -12
grep -E "^link:" $out/pilot/log.txt | head -4
[[ -f $out/spectator/errors.txt ]] && grep -E "^(ERROR|SCRIPT ERROR)" $out/spectator/errors.txt | sort | uniq -c | head -5
# The spectator's last state among the pilot's last 60 (a second's)
last=$(head -1 $out/spectator/last_state.txt 2>/dev/null)
if [[ -n $last ]] && tail -60 $out/flight.jsonl | grep -qF -- "$last"; then
  echo "LINK the spectator's last state is one of the pilot's last"
else
  echo "LINK FAIL: the spectator's last state isn't among the pilot's last"
fi
