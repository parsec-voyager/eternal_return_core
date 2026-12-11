"""Golden vectors for the engine's level module, from the add-on's Python (surface_substitution.level_below()) on
calls captured in flight (a probe saving the parent's tiles, as pickles of their arrays): each cut down to a few
dozen parents, of every kind, and made again by the Python.

    <Blender's python> -I tools/record_engine_level.py vectors/engine/level.json <folders of captured calls>

Whole numbers throughout: to the last digit, in the same order.
"""
import glob, importlib, json, os, pickle, sys, types
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
SS = importlib.import_module("eternal_return.surface_substitution")
SUB = importlib.import_module("eternal_return.substitution")
SS._native = None


class World:
    n, rho = 10, 1.0

    def text(self):
        return "w"


def tiles(level):
    return {"face": level.face.tolist(), "kind": level.kind.tolist(), "rot": level.rot.tolist(),
            "mirror": [bool(m) for m in level.mirror], "coef": level.coef.ravel().tolist()}


cases = []
for folder in folders:
    paths = sorted(glob.glob(f"{folder}/*.pickle"))
    for path in paths[:: max(len(paths) // 5, 1)][:5]:
        call = pickle.load(open(path, "rb"))
        rule = SUB.RULES[call["rule"]]
        p = call["parent"]
        # A few dozen parents: some of each kind, neighbours among them (a straddling rule's shared children)
        most = 40 if call["rule"] == "penrose" else 6
        rows = np.sort(np.concatenate([np.flatnonzero(p["kind"] == k)[:most] for k in rule.kinds]))
        parent = SS.Level(call["d"], World(), np.zeros(3), rule)
        parent.set_tiles(p["face"][rows], p["kind"][rows], p["rot"][rows], p["mirror"][rows], p["coef"][rows])
        child = SS.level_below(World(), parent, np.zeros(3))
        cases.append({"rule": call["rule"], "from": os.path.basename(os.path.dirname(folder)), "parent": tiles(parent), "child": tiles(child)})
        print(cases[-1]["from"], call["rule"], len(parent.face), "->", len(child.face))
json.dump({"about": "level::children against Eternal Return's Python (surface_substitution.level_below()): a level's "
                    "tiles (face, kind, rot, mirror, coef: four whole numbers a tile) and the next level's made from "
                    "them, in the same order.", "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
