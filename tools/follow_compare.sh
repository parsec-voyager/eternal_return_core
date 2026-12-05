#!/bin/zsh
# follow_compare.sh <map> <out> [<the flights' own arguments>...]: a following map against its pilot (the spectator
# view), tests/follow_check.gd all three ways:
# - the pilot's flight (<out>/pilot): its pictures at the named moments, their states (states.jsonl), and the whole
#   flight written down (--record-state: flight.jsonl);
# - a follower given each named state in turn, from a standing start at each (<out>/follower): its pictures, and its
#   state held against the pilot's;
# - the whole recorded flight played back in a follower in real time (<out>/replay): errors, seconds with nothing
#   drawn, its worst tick, and its pictures at the named moments, having followed the whole flight to each.
# Each of the pilot's pictures is compared with each follower's of the same moment: ffmpeg's PSNR, and the share of
# pixels more than 16 levels apart in any channel, by thirds of the picture (where they differ); the worst pair last.
# <map>: a name in godot/maps (torus_strapwork, zoom.scene) or a res:// path. Each flight in a 1280x720 window kept out
# of the way (tools/godot_test.sh), at most FOLLOW_LIMIT s (default 400), its own Godot killed past that.
#   tools/follow_compare.sh torus_strapwork /tmp/follow/torus
#   tools/follow_compare.sh plane_2x2_strapwork /tmp/follow/plane --dive-look=60
set -u
here=${0:A:h}
map=$1
out=${2:A}
shift 2
[[ $map == res://* ]] || map=res://maps/$map
[[ $map == *.json ]] || map=$map.json
size=(--resolution 1280x720)
flight=(--map=$map --test=res://tests/follow_check.gd --window --no-link "$@")
limit=${FOLLOW_LIMIT:-400}

# A flight into <folder> with the arguments after it, at most limit s; its verdict and costs
run() {
    local folder=$1
    shift
    rm -rf $folder
    mkdir -p $folder
    $here/godot_test.sh $folder $size -- $flight "$@" &
    local launcher=$! waited=0
    while kill -0 $launcher 2>/dev/null; do
        sleep 1
        if (( ++waited > limit )); then
            echo "${folder:t}: over $limit s, its Godot killed"
            pkill -f -- "--out=$folder"
            break
        fi
    done
    wait $launcher 2>/dev/null
    grep -E "^FOLLOW (PASS|FAIL)|\(FAIL\)|^FOLLOW (error|cost|dive|climb)" $folder/log.txt
}

# Each of the pilot's pictures against a follower's of the same moment (in <folder>, named <name><suffix>.png), the
# worst pair last
compare() {
    local folder=$1 suffix=$2 worst=1e9 worst_name=none picture name other psnr apart value
    for picture in $out/pilot/*.png(N); do
        name=${picture:t:r}
        other=$folder/$name$suffix.png
        if [[ ! -f $other ]]; then
            echo "$name: no follower's picture"
            continue
        fi
        psnr=$(ffmpeg -hide_banner -i $picture -i $other -lavfi psnr -f null - 2>&1 | grep -o "average:[^ ]*" | cut -d: -f2)
        # The pixels that differ: how many, by how much at most, and where
        apart=$(python3 -I - $picture $other <<'EOF'
import subprocess, sys
def rgb(path):
    size = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height",
                           "-of", "csv=p=0", path], capture_output=True, text=True).stdout.strip()
    data = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                          capture_output=True).stdout
    return *map(int, size.split(",")), data
w, h, a = rgb(sys.argv[1])
_, _, b = rgb(sys.argv[2])
rows, columns, count, most = [0] * 3, [0] * 3, 0, 0
for i in range(0, min(len(a), len(b)), 3):
    d = max(abs(a[i] - b[i]), abs(a[i + 1] - b[i + 1]), abs(a[i + 2] - b[i + 2]))
    most = max(most, d)
    if d > 16:
        count += 1
        p = i // 3
        rows[min(2, 3 * (p // w) // h)] += 1
        columns[min(2, 3 * (p % w) // w)] += 1
print(f"{100.0 * count / (w * h):.2f}% of pixels apart (most {most}), by thirds top/middle/bottom {rows}, "
      f"left/middle/right {columns}")
EOF
)
        echo "$name: PSNR $psnr dB, $apart"
        value=$psnr
        [[ $value == inf ]] && value=1e9
        if (( value < worst )); then
            worst=$value
            worst_name=$name
        fi
    done
    echo "the worst pair: $worst_name, PSNR $worst dB"
}

# (a script that doesn't parse never quits: checked first)
godot=${GODOT_APP:-/Applications/Godot.app}/Contents/MacOS/Godot
for script in res://tests/follow_check.gd res://fly.gd res://main.gd; do
    if $godot --headless --path ${GODOT_PROJECT:-$here:h/godot} --check-only --script $script 2>&1 | grep -q "Parse Error"; then
        echo "$script doesn't parse"
        exit 1
    fi
done
echo "== $map: the pilot"
run $out/pilot --record-state=$out/pilot/flight.jsonl
echo "== the follower, from a standing start at each named moment"
run $out/follower --spectator --states=$out/pilot/states.jsonl
echo "== the pictures: the pilot's against the follower's"
compare $out/follower _follow
echo "== the whole flight played back in a follower, in real time"
run $out/replay --replay-state=$out/pilot/flight.jsonl --states=$out/pilot/states.jsonl
grep -E "^FOLLOW replay|seconds with" $out/replay/log.txt
echo "== the pictures: the pilot's against the replay's, which followed the whole flight to each"
compare $out/replay _replay
