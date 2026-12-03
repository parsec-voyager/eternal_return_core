#!/bin/zsh
# quest_test.sh <out folder> <timeout s> <arg>...: the args written to the app's user://launch_args, the app restarted in the
# headset (with --follow instead of args: the app left running as it is, the user where they are), its log followed: each "XR SHOT <name>" line a picture (<out>/<name>.png, the left eye's half), every line
# with XR or godot errors kept in <out>/log.txt, VrApi lines in <out>/vrapi.txt; ends at XR ... DONE/PASS/FAIL or timeout.
# Each picture three ways: <name>.full.png the headset's whole picture (its two eyes side by side, each turned: the
# displays are canted), <name>.eye.png its middle (the inner half of each eye) and <name>.png that made small.
# A test's app is then restarted plain (the log before that is in <out>/all.txt): left running, the user flew on in it
# with the test's args, a test profile among them, and what they set there went into that, not their own.
A=~/Library/Android/sdk/platform-tools/adb
P=org.eternalreturn.flight
out=$1; limit=$2; shift 2
mkdir -p $out
follow=0
if [[ $1 == --follow ]]; then
  follow=1
  $A logcat -c
else
  printf '%s\n' "$@" | $A shell "run-as $P sh -c 'cat > files/launch_args'"
  $A shell am force-stop $P
  $A logcat -c
  $A shell am start -n $P/com.godot.game.GodotAppLauncher > /dev/null
fi
start=$(date +%s)
seen=0
: > $out/log.txt
while (( $(date +%s) - start < limit )); do
  sleep 1
  PID=$($A shell pidof $P | tr -d '\r')
  [[ -z $PID ]] && continue
  $A logcat -d --pid=$PID 2>/dev/null > $out/all.txt
  grep -E "godot\s*:" $out/all.txt | grep -E "XR |ERROR|SCRIPT|launch args|ErScene|ErSurfaceMap|ErEarth|xr:" | sed 's/^.*godot *: //' > $out/log.txt
  grep "VrApi" $out/all.txt | grep "FPS=" > $out/vrapi.txt
  n=$(grep -c "^XR SHOT" $out/log.txt)
  while (( seen < n )); do
    seen=$((seen + 1))
    name=$(grep "^XR SHOT" $out/log.txt | sed -n "${seen}p" | sed 's/^XR SHOT //' | tr -d '\r' | tr ' /' '__')
    $A exec-out screencap -p > $out/$name.full.png 2>/dev/null
    sips -c 2208 2064 --cropOffset 0 0 $out/$name.full.png --out $out/$name.eye.png > /dev/null 2>&1
    sips -Z 800 $out/$name.eye.png --out $out/$name.png > /dev/null 2>&1
  done
  grep -qE "^XR [A-Z]+ (DONE|PASS|FAIL)" $out/log.txt && break
done
if (( ! follow )); then
  $A shell am force-stop $P
  $A shell am start -n $P/com.godot.game.GodotAppLauncher > /dev/null
fi
cat $out/log.txt
