#!/bin/zsh
# quest_earth.sh [<out folder> [<timeout s> [<arg>...]]]: the Earth in the headset, from nothing: the APK installed
# (godot/build/eternal_return_quest.apk, as exported), Google's key put in the app's user:// (from
# ~/.config/eternal_return/google_maps_key; never printed), then tests/xr_earth.gd run by tools/quest_test.sh (orbit,
# three places, pictures and frame rates; extra args after the timeout, as --dive=20). A billed request (Google's root)
# each run. The headset awake and unlocked, on adb.
A=~/Library/Android/sdk/platform-tools/adb
P=org.eternalreturn.flight
here=${0:A:h}
out=${1:-/tmp/quest_earth}; limit=${2:-150}
(( $# > 2 )) && shift 2 || shift $#
$A install -r $here/../godot/build/eternal_return_quest.apk || exit 1
$A shell "run-as $P sh -c 'mkdir -p files && cat > files/google_maps_key'" < ~/.config/eternal_return/google_maps_key || exit 1
$A logcat -G 16M
$here/quest_test.sh $out $limit --map=res://maps/google_earth.earth.json --test=res://tests/xr_earth.gd --profile=user://test_profile_b.json "$@"
grep -E "FPS=" $out/vrapi.txt | sed -E 's/.*(FPS=[0-9]+\/[0-9]+).*(GPU%=[0-9.]+).*/\1 \2/' | sort | uniq -c | sort -rn | head -12
