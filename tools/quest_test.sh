#!/bin/zsh
# quest_test.sh <out folder> <timeout s> <arg>...: the args written to the app's user://launch_args, the app restarted in the
# headset (with --follow instead of args: the app left running as it is, the user where they are), its log followed: each "XR SHOT <name>" line a picture (<out>/<name>.png, the left eye's half), every line
# with XR or godot errors kept in <out>/log.txt, VrApi lines in <out>/vrapi.txt; ends at XR ... DONE/PASS/FAIL or timeout.
# Each picture three ways: <name>.full.png the headset's whole picture (its two eyes side by side, each turned: the
# displays are canted), <name>.eye.png its middle (the inner half of each eye) and <name>.png that made small.
# A test's app is then restarted plain (the log before that is in <out>/all.txt): left running, the user flew on in it
# with the test's args, a test profile among them, and what they set there went into that, not their own.
# Off a face (its proximity sensor's last event PROX_OFF: on a table, no one need wear it) the headset is woken and held
# awake as if worn for the test; under a session's hold (quest_hold.sh) it is already awake and stays held. Lying still
# since it woke, it never starts tracking (its log says "Device is static" each second), so it has no boundary, and the
# boundary's setup screen blocks every launch ("a Guardian dialog is currently showing"): then the boundary is paused
# for the test. Tracking (worn, or put down after), it is left on. All undone when this ends, however it ends but a
# kill -9: a headset this woke then sleeps. (Held, the headset no longer says whether it is worn: tracking tells.)
A=~/Library/Android/sdk/platform-tools/adb
P=org.eternalreturn.flight
out=$1; limit=$2; shift 2
mkdir -p $out
held=0; woke=0; paused=-
restore() {
  [[ $paused != - ]] && $A shell setprop debug.oculus.guardian_pause ${paused:-0}
  (( woke )) && $A shell am broadcast -a com.oculus.vrpowermanager.automation_disable > /dev/null
  (( woke || held )) && echo "headset: $( [[ $paused != - ]] && echo "boundary back as it was, " )$( (( held )) && echo "still held" || echo "left to sleep")"
  true
}
trap restore EXIT
trap 'exit 1' INT TERM HUP
[[ $(${0:A:h}/quest_hold.sh status 2>/dev/null) == held* ]] && held=1
if (( ! held )) && $A shell dumpsys vrpowermanager | grep -q "LastEvent: PROX_OFF"; then
  woke=1
  $A shell input keyevent KEYCODE_WAKEUP
  $A shell am broadcast -a com.oculus.vrpowermanager.prox_close > /dev/null
fi
now=$($A shell 'date +"%m-%d %H:%M:%S.000"' | tr -d '\r')
if timeout 4 $A logcat -T "$now" -e "Device is static" -m 1 > /dev/null 2>&1; then
  paused=$($A shell getprop debug.oculus.guardian_pause | tr -d '\r')
  $A shell setprop debug.oculus.guardian_pause 1
fi
(( woke || held )) && echo "headset: $( (( held )) && echo "held (quest_hold.sh)" || echo "woken, held awake"), $( [[ $paused != - ]] && echo "lying still: its boundary paused for the test" || echo "tracking: its boundary left on")"
follow=0
if [[ $1 == --follow ]]; then
  follow=1
  $A logcat -c
else
  printf '%s\n' "$@" | $A shell "run-as $P sh -c 'cat > files/launch_args'"
  $A shell am force-stop $P
  # (the log's ring is 256 KiB as the headset starts: with its controllers asleep the runtime writes thousands of
  # lines a second about them, and a test's first half minute was gone from the log before it ended. 16 MiB till
  # the headset restarts)
  $A logcat -G 16M
  $A logcat -c
  $A shell am start -n $P/com.godot.game.GodotAppLauncher > /dev/null
fi
start=$(date +%s)
seen=0
tries=1
: > $out/log.txt
while (( $(date +%s) - start < limit )); do
  sleep 1
  PID=$($A shell pidof $P | tr -d '\r')
  if [[ -z $PID ]]; then
    # The app gone again as it started: launched too soon after an install or a stop, the headset has no surface for
    # it yet ("Couldn't create Android Surface", "Unable to create DisplayServer") and the engine gives up. Launched
    # again after a moment, three times at most (10 December 2026: five tests of a day ended with no result so)
    if (( ! follow && tries < 3 && $(date +%s) - start > 3 )) && $A logcat -d -t 600 2>/dev/null | grep -q "Unable to create DisplayServer"; then
      tries=$((tries + 1))
      echo "headset: the app didn't start (no surface yet): launched again ($tries)"
      $A shell am force-stop $P
      sleep 3
      $A logcat -c
      $A shell am start -n $P/com.godot.game.GodotAppLauncher > /dev/null
      start=$(date +%s)
    fi
    continue
  fi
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
