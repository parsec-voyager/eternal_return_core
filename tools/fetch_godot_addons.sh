#!/bin/zsh
# fetch_godot_addons.sh: the Godot project's third-party add-ons, fetched into godot/addons/ (they aren't kept in git:
# 49 MB of other people's binaries). Now: the Godot OpenXR Vendors plugin (MIT; Meta's loader and the Quest's manifest
# entries: without it the Quest runs the app as a flat window), the release named below, from GitHub. Unpacked in a
# folder of its own, only its addons/godotopenxrvendors copied over; nothing in it is run here. An add-on already there
# at this version is left as it is.
VENDORS=5.2.0-stable
project=${0:A:h:h}/godot
target=$project/addons/godotopenxrvendors
if [[ -f $target/.version ]] && [[ $(<$target/.version) == $VENDORS ]]; then
  echo "godotopenxrvendors $VENDORS: there"
  exit 0
fi
work=$(mktemp -d)
url=https://github.com/GodotVR/godot_openxr_vendors/releases/download/$VENDORS/godotopenxrvendorsaddon.zip
curl -sfL -o $work/addon.zip $url || { echo "not found: $url"; exit 1; }
unzip -q $work/addon.zip -d $work/x || exit 1
found=$(find $work/x -type d -name godotopenxrvendors -path "*addons*" | head -1)
[[ -n $found ]] || { echo "no addons/godotopenxrvendors in $url"; exit 1; }
mkdir -p $project/addons
rm -rf $target
cp -R $found $target
echo $VENDORS > $target/.version
rm -rf $work
echo "godotopenxrvendors $VENDORS: fetched"
