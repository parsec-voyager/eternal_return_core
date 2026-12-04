#!/bin/zsh
# quest_planet.sh <pyramid folder>: a planet's tile pyramid (tools of the add-on's make_planet.py: level<n>.pack and
# its index) put in the headset app's own storage, user://planets/<the folder's name>, where a sphere map that names
# a planet folder the headset hasn't looks for it (ErSphere's planet_folder()). Files already there at their size are
# left. Half a gigabyte for the Blue Marble's seven levels: a minute or so over USB.
set -u
A=~/Library/Android/sdk/platform-tools/adb
P=org.eternalreturn.flight
folder=${1:?the pyramid folder}
name=${folder:t}
$A shell "run-as $P mkdir -p files/planets/$name" || exit 1
for file in $folder/*(.); do
  size=$(stat -f %z $file)
  there=$($A shell "run-as $P stat -c %s files/planets/$name/${file:t} 2>/dev/null" | tr -d '\r')
  if [[ $there == $size ]]; then
    echo "${file:t}: there"
    continue
  fi
  # (exec-in: the file's bytes as they are; a shell's input would be a terminal's text)
  $A exec-in run-as $P sh -c "cat > files/planets/$name/${file:t}" < $file || exit 1
  there=$($A shell "run-as $P stat -c %s files/planets/$name/${file:t}" | tr -d '\r')
  [[ $there == $size ]] || { echo "${file:t}: $there of $size bytes arrived"; exit 1; }
  echo "${file:t}: $size bytes"
done
