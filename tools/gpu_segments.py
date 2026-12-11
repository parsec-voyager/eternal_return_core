"""The headset's GPU by segment of a tests/xr_gpu.gd run (tools/quest_test.sh <out> ... --test=res://tests/xr_gpu.gd):
    python3 tools/gpu_segments.py <out>
Each "XR GPU <segment>" line of <out>/all.txt with the VrApi lines of the seconds after it (the first two left out:
the change settling): the frames a second, the app's GPU time (VrApi's App=, ms a frame) and the GPU's use, each the
segment's median, with the GPU's clock then."""
import re
import statistics
import sys

out = sys.argv[1]
# The Quest 3's GPU's top clock (MHz), what the times are told at
TOP = 680
stamp = re.compile(r"^(\d\d-\d\d) (\d\d):(\d\d):(\d\d)\.(\d+)")


def when(line):
    m = stamp.match(line)
    return None if m is None else int(m.group(2)) * 3600 + int(m.group(3)) * 60 + int(m.group(4)) + int(m.group(5)) / 1000.0


segments, seconds = [], []
for line in open(out + "/all.txt", errors="replace"):
    t = when(line)
    if t is None:
        continue
    if "XR GPU " in line:
        segments.append((t, line.split("XR GPU ", 1)[1].strip()))
    elif "VrApi" in line and "FPS=" in line:
        fps = re.search(r"FPS=(\d+)/", line)
        app = re.search(r"App=([0-9.]+)ms", line)
        use = re.search(r"GPU%=([0-9.]+)", line)
        clock = re.search(r"CPU\d+/GPU=\d+/(\d+),\d+/(\d+)MHz", line)
        if fps and app and use and clock:
            seconds.append((t, int(fps.group(1)), float(app.group(1)), float(use.group(1)), int(clock.group(1)), int(clock.group(2))))
for k, (start, name) in enumerate(segments):
    end = segments[k + 1][0] if k + 1 < len(segments) else start + 12.0
    rows = [s for s in seconds if start + 2.0 <= s[0] < end]
    if name.startswith(("at:", "shaders changed", "DONE")) or not rows:
        if name.startswith("at:"):
            print("  " + name[:200])
        continue
    # (the headset's governor slows the GPU's clock to keep it busy: the same picture takes longer at a lower clock, so
    # the work is the time times the clock, said as the time it would take at TOP MHz)
    work = statistics.median(r[2] * r[5] / TOP for r in rows)
    print(f"  {name:28s} fps {statistics.median(r[1] for r in rows):4.0f}   GPU {statistics.median(r[2] for r in rows):5.1f} ms a frame at "
          f"{statistics.median(r[5] for r in rows):4.0f} MHz (level {statistics.median(r[4] for r in rows):.0f}), use "
          f"{100 * statistics.median(r[3] for r in rows):3.0f}%: {work:5.1f} ms at {TOP} MHz   ({len(rows)} s)")
