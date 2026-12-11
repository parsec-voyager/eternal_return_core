"""Golden vectors for the engine's sphere_world module (a cube sphere map's world and placement, the CPU side), from
the add-on's Python (sphere.py): worlds from the globe down past 2^1024 (their fold, text, normal and kappa), and at
points over them the surface's offset, height and down, rays' hits, the chart backward from a guess, the nearest
lattice point, the anchor's moves (recenter, dive, climb) and points of the cube placed on the sphere.

    <Blender's python> -I tools/record_engine_sphere_world.py vectors/engine/sphere_world.json <a built core's folder>

Floats are kept as their 64 bits, complex numbers as [real, imaginary], whole numbers as decimal strings.
"""
import importlib, json, math, os, random, struct, sys, types
from fractions import Fraction
out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
if len(sys.argv) > 2:
    sys.path.insert(1, sys.argv[2])
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
# sphere.py draws too, but imports Blender's modules only where it does: outside Blender it imports as it is (and a
# stand-in bpy would be taken for the real one by background.py)
sphere =importlib.import_module("eternal_return.sphere")
chart = importlib.import_module("eternal_return.sphere_chart")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
cbits = lambda z: [bits(complex(z).real), bits(complex(z).imag)]
vbits = lambda v: [bits(x) for x in np.asarray(v, dtype=float).reshape(-1)]
rng = random.Random(20261203)


def unit():
    v = np.array([rng.gauss(0, 1) for _ in range(3)])
    return v / np.linalg.norm(v)


def on_cube(N, P):
    """A point off a face's edge by less than a face, turned round the edge onto the cube"""
    P = [Fraction(c) for c in P]
    face = max(range(3), key=lambda i: abs(P[i]) == N)
    for j in range(3):
        if abs(P[j]) > N:
            past = abs(P[j]) - N
            P[face] -= past if P[face] > 0 else -past
            P[j] = N if P[j] > 0 else -N
            face = j
    return P


def deltas_for(world, off=(0.0, 0.0)):
    """Offsets (floats) to points of the cube near the anchor: the anchor, lattice points and points between, across
    an edge where the anchor is by one; each moved by off along the face (so that none is halfway between two points
    of any lattice, where a rounding would pick the nearest)"""
    N, A = world.N, world.A
    face = max(range(3), key=lambda i: abs(A[i]) == N)
    u, v = [i for i in range(3) if i != face]
    reach = min(N, 64)
    out = []
    for du, dv in ((0, 0), (1, 0), (-2, 3), (0.5, -0.75), (2.25, 0.125), (-reach, reach // 4), (reach / 2, -reach)):
        P = list(A)
        P[u] += Fraction(du) + Fraction(off[0])
        P[v] += Fraction(dv) + Fraction(off[1])
        out.append([float(p - a) for p, a in zip(on_cube(N, P), A)])
    # Where the face's corner is near: most of the way to it, and the corner itself (placed from the corner's chart)
    to_corner = [(N if A[i] >= 0 else -N) - A[i] for i in (u, v)]
    if not off[0] and 0 < max(abs(c) for c in to_corner) <= reach:
        for share in (Fraction(7, 8), Fraction(1)):
            P = [Fraction(c) for c in A]
            P[u] += share * to_corner[0]
            P[v] += share * to_corner[1]
            out.append([float(p - a) for p, a in zip(P, A)])
    return out


def told(n, A, rho):
    world = sphere.World(n, A, rho)
    N = world.N
    nA = world.normal()
    entry = {"n": n, "A": [str(c) for c in A], "rho": bits(rho), "text": world.text(),
             "A_f": [str(c) for c in world.A_f], "G": world.G.tolist(), "normal": vbits(nA), "kappa": bits(world.kappa),
             # (a part past a float's range raises in Python)
             "to_corner": cbits(world.to_corner()) if n < 1000 else None,
             "cells": [[level, str(world.cell(level).numerator), str(world.cell(level).denominator)] for level in (0, 1, n, n + 5)],
             "dived": [str(c) for c in world.dived_anchor(7)],
             "climbed": [str(c) for c in sphere.World.climbed_anchor(world.A, min(n, 2))],
             "placed": [], "points": [], "rays": [], "inverse": [], "moves": []}
    # Points of the cube placed on the sphere
    deltas = deltas_for(world)
    view = max(1.0, float(np.abs(deltas).max()) * 2.0)
    # (a lift past a float's range, R times it deep down, raises in Python)
    for lift in (0.0, 1e-3) if n < 1000 else (0.0,):
        points, normals = sphere.placed(world, deltas, view, lift)
        entry["placed"].append({"deltas": vbits(deltas), "view": bits(view), "lift": bits(lift),
                                "offsets": vbits(sphere.surface_offsets(world, deltas, view)),
                                "points": vbits(points), "normals": vbits(normals)})
    # Points over them (and under), and anywhere near the anchor: the surface below, the nearest lattice point
    on_sphere = sphere.placed(world, deltas_for(world, (0.137, -0.091)), view)[0]
    ps = [on_sphere[k] + rho * h * nA for k, h in ((0, 0.25), (1, 0.0), (2, 3.0), (3, -0.125), (4, 0.5), (5, 40.0), (6, 1e-6))]
    ps += [rho * size * unit() for size in (0.3, 5.0, 300.0)]
    if n <= 10:
        ps += [rho * N * (unit() * rng.uniform(0.5, 1.5) - nA), rho * N * (1.5 * unit() - nA)]
    for p in ps:
        point = {"p": vbits(p), "offset": vbits(sphere.surface_offset(world, p)), "height": bits(sphere.height(world, p)),
                 "down": vbits(sphere.down(world, p)), "nearest": []}
        for k in (0, 1, 3):
            if k <= n:
                A_new, offset = sphere.nearest_vertex(world, p, 1 << k)
                # (the lattice point as its step from the anchor: deep down its own numbers are a thousand digits)
                point["nearest"].append([k, [str(c - a) for c, a in zip(A_new, A)], vbits(offset)])
        entry["points"].append(point)
    # Rays from over the surface: down at it, along it, away from it, and from inside
    for c in (ps[0], ps[5], ps[3]):
        for r in (-nA, unit(), -nA + 0.5 * unit(), 1e-3 * (unit() - 2.0 * nA)):
            entry["rays"].append([vbits(c), vbits(r), bits(sphere.ray_hit(world, c, r))])
    # The chart backward from a guess: right, far too small, far too big
    ms = np.array([sphere.surface_offset(world, p) for p in ps[1:5]])
    for guess, jacobian, estimate in ((float(np.linalg.norm(ms, axis=1).max()) * 4.0, False, False), (1e-9, True, False),
                                      (2.0 ** 40, False, True)):
        charts, mf, R, found = sphere.inverse_from_guess(world, ms, guess, jacobian=jacobian, estimate=estimate)
        entry["inverse"].append({"m": vbits(ms), "guess": bits(guess), "jacobian": jacobian, "estimate": estimate,
                                 "e_delta": [charts.anchor.e_delta, charts.corner.e_delta], "mf": vbits(mf), "R": vbits(R),
                                 "D": [cbits(z) for z in found[0]],
                                 "J": [cbits(z) for z in np.asarray(found[1]).reshape(-1)] if jacobian else None,
                                 "corner": [bool(c) for c in found[-1]]})
    # The anchor's moves, one after the other on one world
    moving = sphere.World(n, A, rho)
    for k, p in enumerate((ps[0], ps[1], ps[2], ps[6], ps[5], ps[7], ps[8])):
        offset = sphere.recenter(moving, p, 1.0 if k % 2 == 0 else 2.5)
        entry["moves"].append({"move": "recenter", "p": vbits(p), "reach": bits(1.0 if k % 2 == 0 else 2.5),
                               "offset": None if offset is None else vbits(offset), "text": moving.text()})
    sphere.dive(moving, 3)
    entry["moves"].append({"move": "dive", "k": 3, "text": moving.text(), "normal": vbits(moving.normal())})
    for k in (2, 5, n + 9):
        can = sphere.can_climb(moving, k)
        move = {"move": "climb", "k": k, "can": can, "p": vbits(ps[4])}
        if can:
            move["offset"] = vbits(sphere.climb(moving, k, ps[4]))
        move["text"] = moving.text()
        entry["moves"].append(move)
    return entry


worlds = []
for n, rhos in ((3, (1.0, 0.37)), (10, (1.0,)), (60, (2.5,)), (200, (1.0,)), (1100, (1.0, 0.37)), (1500, (1.0, 0.37))):
    N = 1 << n
    anchors = [(N, 0, 0), (0, -N, 0), (N, N, 0), (-N, N, -N), (N - 1, -N, 1 - N), (N // 2, N // 4 + 1, -N),
               (-N, 5 * N // 8, 3), (3, N, N - 2), (N // 2, N // 2, N), (-N, 0, N), (N - 3, N - 4, -N)]
    for k, A in enumerate(anchors):
        # (past 2^1070 kappa is 0: the sphere is flat to a float, but for its chart)
        if (n in (10, 200) and k % 4 != 3 or n == 60 and k % 3 != 1 or n == 1100 and k not in (0, 2, 4, 6, 10)
                or n == 1500 and k not in (4, 5) or n == 3 and k in (1, 6, 9)):
            continue
        worlds.append(told(n, A, rhos[k % len(rhos)]))

constants = {"GUESS_GROWTH": bits(sphere.GUESS_GROWTH), "GUESS_TRIES": sphere.GUESS_TRIES,
             "GUESS_SLACK": bits(sphere.GUESS_SLACK), "unit_angle": bits(sphere.World.unit_angle),
             "level_shift": sphere.World.level_shift, "chart_sign": sphere.World.chart_sign}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "worlds": worlds}, f, separators=(",", ":"))
print(f"{len(worlds)} worlds, {sum(len(w['points']) for w in worlds)} points, {sum(len(w['rays']) for w in worlds)} rays, "
      f"{sum(len(w['moves']) for w in worlds)} moves")
print(f"{out}: {os.path.getsize(out)} bytes")
