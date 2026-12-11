"""Golden vectors for the engine's motif module (the floors' motifs: what a tile of a rule, or a lattice cell, is
painted with), from the add-on's Python: motif.py (Hankin, Edges, Pieces and the cutting under them), the rules' own
lines and convex pieces (penrose.lines(), pieces(); darb_imam.lines(), pieces()), and what surface_substitution.py
makes of a motif for a level's build (motif_bars(): codes, middles, sizes; bar_span(); outermost()).

    <Blender's python> -I tools/record_engine_motif.py vectors/engine/motif.json <a built core's folder>

- "lines": each rule's kinds' convex pieces, and their lines at a few contact angles (null where the Python finds a
  ray no partner: Darb-i Imam's tiles at 90 degrees and at 0).
- "motifs": both rules' motifs as the maps' settings make them (surface_substitution.motifs_of(): the outlined bars
  and their cores alone, at the defaults; Penrose's "edges" style at its own; other angles and widths), every kind.
- "cells": the designs' cell motifs (designs.floor_settings(): strapwork, the triangle maps' strapwork, the Inferno's),
  outlined and their cores alone, the three kinds of cell.
- "direct": the cutting on its own (clip_to_left(), subtract_convex(), polygon_area(), across(), outlined()), on
  polygons in general position.
A laid-out kind: its polygons (padded, corners in the Python's order), counts, edges, paints and boxes, and for each
mirroring its codes, middles, sizes, span and outermost corners. Floats as their 64 bits.
"""
import importlib, json, os, random, struct, sys, types
import numpy as np
out, core_folder = sys.argv[1], sys.argv[2]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
sys.path.insert(1, core_folder)
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
SS = importlib.import_module("eternal_return.surface_substitution")
SUB = importlib.import_module("eternal_return.substitution")
M = importlib.import_module("eternal_return.motif")
designs = importlib.import_module("eternal_return.designs")
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
flat = lambda points: [bits(x) for x in np.asarray(points, dtype=float).ravel()]


def laid(motif, kind):
    """A kind of a motif as lay_out() left it, and what a level's build takes of it for each mirroring"""
    polygons, counts = motif.bars[kind]
    reverse, _counts = motif.bars_reversed[kind]
    # The mirrored tiles' polygons are the same corners the other way round: not recorded, held to that
    for p, r, n in zip(polygons, reverse, counts):
        assert np.array_equal(r[:n], p[:n][::-1]) and not r[n:].any() and not p[n:].any()
    lo, hi = motif.boxes[kind]
    mirrors = []
    for mirror in (False, True):
        _polygons, _counts, codes, corners, middles, by_size = SS.motif_bars(motif, kind, mirror)
        mirrors.append({"codes": codes.tolist(), "middles": flat(middles),
                        "by_size": [[size, rows.tolist()] for size, rows in by_size.items()],
                        "span": bits(SS.bar_span(motif, kind, mirror)),
                        "probe": [int(i) for i in SS.outermost(corners)]})
    return {"width": int(polygons.shape[1]), "polygons": flat(polygons), "counts": counts.tolist(),
            "edges": [bool(e) for e in motif.edges[kind]], "paints": motif.paints[kind].tolist(),
            "lo": flat(lo), "hi": flat(hi), "mirrors": mirrors}


# ----- the rules' lines and pieces -----
lines = []
for name in ("penrose", "darb_imam"):
    rule = SUB.RULES[name]
    assert list(rule.kinds) == list(range(len(rule.kinds)))
    for kind in rule.kinds:
        for theta in (54.0, 72.0, 45.0, 36.0, 60.5, 80.0, 18.0, 90.0, 0.0):
            try:
                found = flat([list(a) + list(b) for a, b in rule.module.lines(kind, theta)])
            except AssertionError:
                found = None
            lines.append({"rule": name, "kind": int(kind), "theta": bits(theta), "lines": found,
                          "pieces": [flat(piece) for piece in rule.module.pieces(kind)]})

# ----- the rules' motifs -----
motifs = []


def rule_motifs(name, style, half_width, outline):
    """A map's two motifs for these settings, as surface_substitution.motifs_of() makes them: the outlined bars, and
    their cores alone"""
    rule = SUB.RULES[name]
    core = half_width * (1.0 - 2.0 * outline)
    for width, share in ((half_width, outline), (core, 0.0)):
        motif = (M.Edges if style == "edges" else M.Hankin)(rule, style, width, share)
        assert motif.paint_names == ["bar"]
        motifs.append({"rule": name, "style": style, "half_width": bits(width), "outline": bits(share),
                       "kinds": [laid(motif, kind) for kind in rule.kinds]})
        print(name, style, width, share, [len(motif.bars[kind][1]) for kind in rule.kinds])


D = SS.DEFAULTS
for name in ("penrose", "darb_imam"):
    rule_motifs(name, D["style"], D["half_width"], D["outline"])
rule_motifs("penrose", "edges", 0.012, D["outline"])
rule_motifs("penrose", "hankin72", 0.02, 0.1)
rule_motifs("darb_imam", "hankin45", 0.012, 0.4)
rule_motifs("darb_imam", "edges", 0.012, 0.25)

# ----- the cells' motifs -----
cells = []
for name, triangles in (("strapwork", False), ("strapwork", True), ("inferno", False)):
    settings = designs.floor_settings(name, triangles)
    pieces = [(np.reshape(np.array(list(p["uv"]), dtype=float), (-1, 2)), str(p["paint"])) for p in settings["pieces"]]
    share, strips = float(settings["outline"]), list(settings.get("strips") or [])
    for cores in (False, True):
        # surface_substitution.motif_of(): outlined, and (outline 0) the cores alone
        motif = M.Pieces(pieces, share, cores=cores, strips=strips)
        cells.append({"name": name + ("_triangles" if triangles else ""), "outline": bits(share), "cores": cores,
                      "strips": strips, "pieces": [{"uv": flat(polygon), "paint": paint} for polygon, paint in pieces],
                      "paint_names": motif.paint_names, "kinds": [laid(motif, kind) for kind in range(len(M.CELLS))]})
        print(name, triangles, cores, [len(motif.bars[kind][1]) for kind in range(len(M.CELLS))])

# ----- the cutting on its own -----
random.seed(5)


def convex(count, middle, radius):
    """A convex polygon, counterclockwise: points of a circle at sorted angles, the circle a little out of round"""
    angles = sorted(random.uniform(0.0, 2.0 * np.pi) for _ in range(count))
    return [np.array([middle[0] + radius * np.cos(t), middle[1] + 0.8 * radius * np.sin(t)]) for t in angles]


clips, subtracts, acrosses, outlines = [], [], [], []
for _ in range(24):
    polygon = convex(random.randint(3, 8), (random.uniform(-1, 1), random.uniform(-1, 1)), random.uniform(0.3, 2.0))
    a, b = (np.array([random.uniform(-1.5, 1.5), random.uniform(-1.5, 1.5)]) for _ in range(2))
    clips.append({"polygon": flat(polygon), "a": flat(a), "b": flat(b), "out": flat(M.clip_to_left(polygon, a, b)),
                  "area": bits(M.polygon_area(polygon))})
for _ in range(24):
    polygon = convex(random.randint(3, 7), (random.uniform(-1, 1), random.uniform(-1, 1)), random.uniform(0.5, 2.0))
    hole = convex(random.randint(3, 7), (random.uniform(-1.5, 1.5), random.uniform(-1.5, 1.5)), random.uniform(0.3, 1.5))
    subtracts.append({"polygon": flat(polygon), "hole": flat(hole),
                      "out": [flat(part) for part in M.subtract_convex(polygon, hole)]})
for _ in range(6):
    quad = convex(4, (0.5, 0.5), 0.4)
    start, end = sorted((random.uniform(0, 1), random.uniform(0, 1)))
    acrosses.append({"quad": flat(quad), "start": bits(start), "end": bits(end), "out": flat(M.across(quad, start, end))})
# outlined() on bars it meets nowhere else: crossing in the open, a joint of two, a joint of three (no miter), a bar
# ending short of the piece's edge, in a piece of five corners and in two pieces
five = convex(5, (0.0, 0.0), 1.0)
mid = lambda i, j, t=0.5: five[i] + (five[j] - five[i]) * t
for pieces, segments, h, share in (
        ([five], [(mid(0, 1), mid(2, 3)), (mid(1, 2), mid(3, 4)), (mid(4, 0), np.array([0.05, -0.1]))], 0.03, 0.25),
        ([five], [(mid(0, 1), np.array([0.1, 0.05])), (np.array([0.1, 0.05]), mid(2, 3)), (mid(3, 4), mid(4, 0))], 0.02, 0.3),
        ([five], [(mid(0, 1), np.zeros(2)), (np.zeros(2), mid(2, 3)), (np.zeros(2), mid(3, 4))], 0.04, 0.1),
        ([[five[0], five[1], five[2]], [five[0], five[2], five[3], five[4]]],
         [(mid(0, 1), mid(3, 4)), (mid(1, 2), mid(4, 0)), (mid(2, 3), np.array([-0.2, 0.1]))], 0.025, 0.45)):
    polygons, flags = M.outlined(segments, pieces, h, share)
    outlines.append({"pieces": [flat(piece) for piece in pieces], "segments": flat([list(a) + list(b) for a, b in segments]),
                     "half_width": bits(h), "outline": bits(share), "polygons": [flat(p) for p in polygons],
                     "edges": [bool(f) for f in flags]})
    print("outlined", len(polygons), sum(flags))

json.dump({"about": "motif (Motif, hankin(), edges(), cells(), lines(), tile_pieces(), outlined() and the cutting) "
                    "against Eternal Return's Python (motif.py; penrose.py's and darb_imam.py's lines() and pieces(); "
                    "surface_substitution.motif_bars(), bar_span(), outermost()); floats as bits.",
           "lines": lines, "motifs": motifs, "cells": cells,
           "direct": {"clip": clips, "subtract": subtracts, "across": acrosses, "outlined": outlines}},
          open(out, "w"), separators=(",", ":"))
print(len(lines), "lines,", len(motifs), "motifs,", len(cells), "cell motifs,", os.path.getsize(out) // 1024, "KB")
