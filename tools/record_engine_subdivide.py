"""Golden vectors for the engine's subdivide module (a few faces of a mesh split by their scheme's rules, exactly),
from the add-on's Python (subdivision.LocalMesh and LoopMesh) on small meshes: a cube and a torus of quads
(Catmull-Clark: corners of three, all regular), an open grid of quads (a boundary), a tetrahedron and an octahedron
(Loop's, with Warren's weights: corners of three and of four), an open fan of triangles, and a capped cylinder
(quads and triangles together, Stam and Loop's: "sides" 0).

    <Blender's python> -I tools/record_engine_subdivide.py vectors/engine/subdivide.json <a built core's folder>

Each case: the mesh (its points as whole numbers in decimal, its vertices' valences, faces, scale and boundary), then
for the mesh itself, its split, the split's split and the faces round its first face (around()) the same again with
what they answer: each face's control points (or null), each vertex's limit point where its ring is whole (fractions
as [numerator, denominator]), and the split's children. In floats too ("floats": the first split's points, as their
64 bits). And the shapes ("shapes"): of the faces round the mesh's first face (the mesh's vertices in its order), its
key, control points, corners' limit masks and children, each child's key and matrix, and the children's the same.
"""
import importlib, json, os, struct, sys, types
from fractions import Fraction
out, core_folder = sys.argv[1], sys.argv[2]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
sys.path.insert(1, core_folder)
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
subdivision = importlib.import_module("eternal_return.subdivision")
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]


def closed(loops):
    """Every vertex's valence, and the open edges, of a mesh's faces"""
    valence, edges = {}, {}
    for loop in loops:
        for s, x in enumerate(loop):
            valence[x] = valence.get(x, 0) + 1
            y = loop[(s + 1) % len(loop)]
            edges[(min(x, y), max(x, y))] = edges.get((min(x, y), max(x, y)), 0) + 1
    return valence, {e for e, count in edges.items() if count == 1}


def cube():
    points = {i: (37 * (i & 1) - 11, 29 * ((i >> 1) & 1) + 5, 41 * ((i >> 2) & 1) - 3) for i in range(8)}
    return points, [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)]


def torus(n=5, m=4):
    points = {i * m + j: (17 * i * i - 3 * j, 13 * j * j + i, 7 * i * j - 5) for i in range(n) for j in range(m)}
    at = lambda i, j: (i % n) * m + (j % m)
    return points, [(at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)) for i in range(n) for j in range(m)]


def grid(n=4):
    points = {i * (n + 1) + j: (10 * i + j * j, 10 * j - i, i * j) for i in range(n + 1) for j in range(n + 1)}
    at = lambda i, j: i * (n + 1) + j
    return points, [(at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)) for i in range(n) for j in range(n)]


def tetrahedron():
    return {0: (9, 9, 9), 1: (9, -8, -7), 2: (-10, 9, -9), 3: (-9, -9, 11)}, [(0, 1, 2), (0, 3, 1), (0, 2, 3), (1, 3, 2)]


def octahedron():
    points = {0: (20, 1, 0), 1: (-19, 0, 2), 2: (1, 21, 0), 3: (0, -20, 3), 4: (2, 0, 22), 5: (0, 1, -21)}
    return points, [(0, 2, 4), (2, 1, 4), (1, 3, 4), (3, 0, 4), (2, 0, 5), (1, 2, 5), (3, 1, 5), (0, 3, 5)]


def fan(n=3):
    points = {i * (n + 1) + j: (8 * i + 3 * j, 9 * j - i * i, i + j) for i in range(n + 1) for j in range(n + 1)}
    at = lambda i, j: i * (n + 1) + j
    loops = []
    for i in range(n):
        for j in range(n):
            loops += [(at(i, j), at(i + 1, j), at(i, j + 1)), (at(i + 1, j), at(i + 1, j + 1), at(i, j + 1))]
    return points, loops


def cylinder(around=5, rings=3):
    """Quads round its side, a fan of triangles on each end (quads and triangles together: Stam and Loop's)"""
    points, loops = {}, []
    for k in range(rings):
        for j in range(around):
            points[k * around + j] = (31 * ((j * 7) % around) - 9 * j * j, 17 * j - 4 * k * k, 40 * k + j)
    for k in range(rings - 1):
        for j in range(around):
            loops.append((k * around + j, k * around + (j + 1) % around, (k + 1) * around + (j + 1) % around,
                          (k + 1) * around + j))
    low, high = rings * around, rings * around + 1
    points[low], points[high] = (3, 5, -30), (-2, 7, 40 * rings + 25)
    for j in range(around):
        loops.append((low, (j + 1) % around, j))
        loops.append((high, (rings - 1) * around + j, (rings - 1) * around + (j + 1) % around))
    return points, loops


def told(mesh, split=True):
    """A mesh as the vectors keep it, with its answers (and its split's children)"""
    ids = sorted(mesh.points)
    entry = {
        "points": {str(x): [str(int(c)) for c in mesh.points[x]] for x in ids},
        "valence": {str(x): int(mesh.valence[x]) for x in ids},
        "loops": [list(loop) for loop in mesh.loops],
        "scale": str(int(mesh.scale)),
        "boundary": sorted([a, b] for a, b in mesh.boundary),
        "control": [mesh.control(t) for t in range(len(mesh.loops))],
        "regular": [x for x in ids if mesh.regular(x)],
        "limit": {str(x): [[str(Fraction(c).numerator), str(Fraction(c).denominator)] for c in mesh.limit(x)]
                  for x in ids if mesh.complete(x)},
    }
    if split:
        finer, children = mesh.subdivide()
        entry["children"] = children
        entry["finer"] = finer
    return entry


def key_of(key):
    loops, valence, boundary = key
    return {"loops": [list(l) for l in loops], "valence": list(valence), "boundary": [list(e) for e in boundary]}


def shape_told(shape, depth):
    """A shape as the vectors keep it: its key, its control points, its corners' limit masks, and its children (each
    one's key and matrix, floats as their bits; depth more levels of them told the same)"""
    entry = {"key": key_of((shape.loops, shape.valence, shape.boundary)), "n": shape.n, "control": shape.control,
             "limits": [[bits(c) for c in row] for row in shape.limits()], "children": []}
    for c in range(4):
        child, matrix = shape.child(c)
        if child is None:
            entry["children"].append(None)
            continue
        told_child = {"key": key_of((child.loops, child.valence, child.boundary)),
                      "matrix": [[bits(c) for c in row] for row in matrix]}
        if depth:
            told_child["shape"] = shape_told(child, depth - 1)
        entry["children"].append(told_child)
    return entry


cases = []
for name, make, kind in (("cube", cube, 4), ("torus of quads", torus, 4), ("open grid of quads", grid, 4),
                         ("tetrahedron", tetrahedron, 3), ("octahedron", octahedron, 3), ("open fan of triangles", fan, 3),
                         ("capped cylinder", cylinder, 0)):
    points, loops = make()
    valence, boundary = closed(loops)
    Mesh = subdivision.LocalMesh if kind == 4 else subdivision.LoopMesh if kind == 3 else subdivision.QuadTriMesh
    mesh = Mesh(points, valence, loops, 1, boundary)
    whole = told(mesh)
    first = whole.pop("finer")
    once = told(first)
    second = once.pop("finer")
    twice = told(second, split=False)
    round_first, at = first.around(0)
    near = told(round_first)
    near.pop("finer")
    floats = Mesh({x: tuple(float(c) for c in p) for x, p in points.items()}, valence, loops, 1.0, boundary).subdivide()[0]
    # The shapes: of the faces round the mesh's first face, its children's and theirs
    about, at0 = mesh.around(0)
    root, order = subdivision.shape_of(about, at0)
    shapes = {"order": list(order), "root": shape_told(root, 1)}
    cases.append({"name": name, "sides": kind, "mesh": whole, "once": once, "twice": twice, "shapes": shapes,
                  "around": {"of": 0, "at": at, "mesh": near},
                  "floats": {str(x): [bits(c) for c in floats.points[x]] for x in sorted(floats.points)}})
    print(f"{name}: {len(loops)} faces, split {len(first.loops)} and {len(second.loops)}, around {len(round_first.loops)}")
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "cases": cases}, f)
print(f"{out}: {os.path.getsize(out)} bytes")
