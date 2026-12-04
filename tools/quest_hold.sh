#!/bin/zsh
# quest_hold.sh on [hours] | off | status: the headset held awake as if worn for a working session, so it never sleeps
# and so never locks: unlocked once by the user, it stays unlocked on their head and on the table while their flights
# and the tests take turns (putting it on or taking it off doesn't end the hold). A session's length is the user's:
# told when 3 hours are up, they say whether to go on (`on` again) or stop (`off`); the hold never ends mid-test on
# its own. Its only own end is a safety stop for a forgotten hold, 8 hours after `on` unless given (with no one left
# to answer, or this session closed): timed on the headset itself (a shell there, its pid and end time in
# /data/local/tmp/er_hold*), so it comes with the Mac asleep or its cable out. Ended, the headset sleeps (and locks)
# after its own sleep timer. quest_test.sh leaves a hold on.
A=~/Library/Android/sdk/platform-tools/adb
F=/data/local/tmp/er_hold
# (kill -9: the headset's sh doesn't die of a TERM while it waits on its sleep)
stop_timer() { $A shell "kill -9 \$(cat $F.pid 2>/dev/null) 2>/dev/null; rm -f $F $F.pid" }
case $1 in
on)
  secs=$(printf %.0f $(( ${2:-8} * 3600.0 )))
  stop_timer
  # The timer ends only its own hold (the end time it was given still in $F): one left over from an earlier hold
  # never ends a later one. Its script is the same every time, so rewriting it under a running one changes nothing.
  printf '%s\n' "echo \$\$ > $F.pid" 'sleep $1' "[ \"\$(cat $F 2>/dev/null)\" = \"\$2\" ] || exit 0" \
    'am broadcast -a com.oculus.vrpowermanager.automation_disable > /dev/null' "rm -f $F $F.pid" |
    $A shell "cat > $F.sh"
  end=$(( $($A shell date +%s | tr -d '\r') + secs ))
  $A shell "echo $end > $F"
  $A shell input keyevent KEYCODE_WAKEUP
  $A shell am broadcast -a com.oculus.vrpowermanager.prox_close > /dev/null
  $A shell "nohup sh $F.sh $secs $end > /dev/null 2>&1 &"
  $0 status
  ;;
off)
  stop_timer
  $A shell am broadcast -a com.oculus.vrpowermanager.automation_disable > /dev/null
  echo "hold off: the headset sleeps (and locks) after its own sleep timer"
  ;;
status)
  until=$($A shell "kill -0 \$(cat $F.pid 2>/dev/null) 2>/dev/null && cat $F" | tr -d '\r')
  if [[ -n $until ]]; then
    left=$(( (until - $(date +%s)) / 60 ))
    echo "held: safety stop at $(date -r $until +%H:%M) ($(( left / 60 )) h $(( left % 60 )) min left)"
  else
    echo "no hold"
  fi
  $A shell dumpsys vrpowermanager | grep -E "Virtual proximity state|LastEvent"
  ;;
*)
  echo "usage: quest_hold.sh on [safety stop hours, 8] | off | status"; exit 1
  ;;
esac
