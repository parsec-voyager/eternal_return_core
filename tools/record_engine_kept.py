"""Golden vectors for the engine's kept module (a substitution map's level as it's kept: its tiles, its faces' roots
and the tiles' places from them), from the add-on's Python (surface_substitution.level_zero(), level_below(),
Level.take() and Level.reroot()) on labeled faces made here: Penrose rhombs (thin and thick, their two halves as
surface_substitution.Faces.rhombs() labels them) and Darb-i Imam tiles (one of each kind a face), walked down a few
levels, trimmed on the way and re-rooted at small limits. (level_below()'s children are the installed core's there,
level::children(), itself held to the Python by level.json; the roots, the places and the re-rooting are the Python's.)

    <Blender's python> -I tools/record_engine_kept.py vectors/engine/kept.json <a built core's folder>

Each case: the rule, the world's levels and rho, each face's level 0 tiles (kind, rot, mirror, tau), the faces near
(in the order the level takes them), whether roots are on their faces (a curved chart's: each face's corner 0), and
the steps, each with the level after it: its d, scale, roots (face, tau), tiles and their places from their roots.
Floats as their 64 bits, ring coefficients of any size in decimal.
"""
import importlib, json, os, struct, sys, types
import numpy as np
out, core_folder = sys.argv[1], sys.argv[2]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
sys.path.insert(1, core_folder)
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
SS = importlib.import_module("eternal_return.surface_substitution")
SUB = importlib.import_module("eternal_return.substitution")
penrose = importlib.import_module("eternal_return.penrose")
RING = SS.RING
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
element = lambda z: [str(int(c)) for c in z]


class World:
    """What level_zero() and Level read of a world: deep enough that level 0 takes the faces it's given"""

    def __init__(self, n, rho, flat):
        self.n, self.rho = n, rho
        self.topology = types.SimpleNamespace(chart=types.SimpleNamespace(flat_cells=flat))

    def text(self):
        return "w"


def state(level):
    return {"d": int(level.d), "scale": bits(level.scale),
            "roots": [[int(f), element(r[0])] for f, r in level.roots.items()],
            "face": level.face.tolist(), "kind": level.kind.tolist(), "rot": level.rot.tolist(),
            "mirror": [bool(m) for m in level.mirror], "coef": level.coef.ravel().tolist(),
            "rel": [bits(x) for x in level.rel.ravel()]}


def rhomb_faces(kinds):
    """Each rhomb face's two halves, as Faces.rhombs() labels them"""
    e2 = {penrose.THIN: RING.power(4), penrose.THICK: RING.power(2)}
    tiles = []
    for kind in kinds:
        c = RING.add(RING.one, e2[kind])
        tiles.append([penrose.solve(kind, RING.one, RING.zero, c), penrose.solve(kind, e2[kind], RING.zero, c)])
    return tiles


def walk(name, tiles, near, n, rho, flat, plan):
    """A case: level 0 of the faces near, then the plan's steps ("below"; ("take", every, most): every so many tiles
    kept, at most so many; ("reroot", limit))"""
    rule = SUB.RULES[name]
    faces = types.SimpleNamespace(rule=rule, tiles=tiles)
    world = World(n, rho, flat)
    center = np.zeros(3)
    level = SS.level_zero(world, faces, types.SimpleNamespace(uv={f: None for f in near}), center, 1.0)
    steps = [{"op": "zero", "after": state(level)}]
    for step in plan:
        if step == "below":
            level = SS.level_below(world, level, center)
            steps.append({"op": "below", "after": state(level)})
        elif step[0] == "take":
            rows = np.arange(len(level.face))[::step[1]][:step[2]]
            level.take(rows)
            steps.append({"op": "take", "rows": rows.tolist(), "after": state(level)})
        else:
            level.reroot(step[1])
            steps.append({"op": "reroot", "limit": int(step[1]), "after": state(level)})
    print(name, "flat" if flat else "curved", [len(s["after"]["face"]) for s in steps])
    return {"rule": name, "levels": n, "rho": bits(rho), "on_face": not flat, "near": [int(f) for f in near],
            "faces": [[[int(k), int(r), bool(m), element(tau)] for k, r, m, tau in face] for face in tiles],
            "steps": steps}


cases = []
rhombs = rhomb_faces([penrose.THIN, penrose.THICK, penrose.THICK, penrose.THIN, penrose.THICK])
descent = ["below", "below", "below", ("reroot", 2), "below", ("take", 3, 80), "below", ("reroot", 4), "below",
           ("take", 2, 120), ("reroot", 3), "below", ("reroot", 1 << 40)]
cases.append(walk("penrose", rhombs, [3, 0, 4], 30, 1.0, True, descent))
cases.append(walk("penrose", rhombs, [1, 2], 1100, 0.37, False, descent))
# Darb-i Imam: a tile of each kind a face, turned and placed off the origin (its children straddle their parents:
# the same child under two of them, kept once)
darb = SUB.RULES["darb_imam"]
girih = [[(int(kind), (3 * i + 1) % 10, False, (2 * i - 3, i, 1 - i, 2))] for i, kind in enumerate(darb.kinds)]
girih.append([(int(darb.kinds[0]), 0, False, (0, 0, 0, 0)), (int(darb.kinds[0]), 0, False, (1, 0, 0, 0)),
              (int(darb.kinds[-1]), 4, False, (-2, 1, 0, 1))])
short = ["below", ("reroot", 3), ("take", 41, 9), "below", ("reroot", 5), ("take", 2, 400)]
cases.append(walk("darb_imam", girih, [len(girih) - 1, 1, 0], 40, 2.5, True, short))
cases.append(walk("darb_imam", girih, [2, 3, 0], 26, 1.0, False, short))
json.dump({"about": "kept::Kept against Eternal Return's Python (surface_substitution.level_zero(), level_below(), "
                    "Level.take(), Level.reroot()): a level's roots and tiles after each step of a walk down from "
                    "labeled faces; floats as bits, ring coefficients in decimal.", "cases": cases},
          open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
