"""Check a eternal_return_core implementation against the golden vectors and the spec's extra properties.

Run from anywhere (stdlib only, Python 3.13+):

    python3 -I python/tests/test_vectors.py

``ERC_IMPL`` picks what is tested: ``reference`` (the pure-Python model), ``native`` (the compiled module, which
must exist) or ``auto`` (default: whatever the package exposes, native if built). After the tests a summary of the
worst error per vector file is printed, both absolute and as a fraction of the tolerance, so the headroom is visible.
"""

import json
import math
import os
import random
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PYTHON_DIR = HERE.parent
VECTORS = PYTHON_DIR.parent / "vectors"
sys.path.insert(0, str(PYTHON_DIR))


def load_implementation():
    """Import the implementation named by ERC_IMPL; returns (module, name)."""
    choice = os.environ.get("ERC_IMPL", "auto").strip().lower()
    if choice == "reference":
        from eternal_return_core import reference as impl
        return impl, "reference"
    if choice == "native":
        from eternal_return_core import _native as impl  # an ImportError here is the right failure: nothing to test
        return impl, "native"
    if choice == "auto":
        import eternal_return_core as impl
        return impl, impl.IMPLEMENTATION
    raise SystemExit(f"ERC_IMPL must be reference, native or auto, not {choice!r}")


zgc, IMPL_NAME = load_implementation()

# Tolerances from spec/vectors.md. The recordings ran in float32, hence the loose bounds.
POS_TOL = 1e-4
VEL_TOL = 1e-4
ORI_TOL = 5e-4
RATE_TOL = 1e-5

# Worst errors seen, filled in by the tests and printed after the run:
# WORST[file][check][quantity] = (absolute error, error / tolerance, step index)
WORST = {}


# ---------------------------------------------------------------------------------------------------------------
# Small vector and quaternion helpers, written here so they don't depend on the implementation under test
# ---------------------------------------------------------------------------------------------------------------

def norm(a):
    return math.sqrt(sum(c * c for c in a))


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def qmul(a, b):
    aw, ax, ay, az = a
    bw, bx, by, bz = b
    return (aw * bw - ax * bx - ay * by - az * bz,
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw)


def rotate(q, v):
    """Rotate vector v by unit quaternion q (q v q*)."""
    w, x, y, z = qmul(qmul(q, (0.0, *v)), (q[0], -q[1], -q[2], -q[3]))
    return (x, y, z)


def quat_angle_spec(q1, q2):
    """The vectors.md orientation error: 2·acos(min(1, |q1·q2|)), sign-insensitive."""
    return 2 * math.acos(min(1.0, abs(dot(q1, q2)) / (norm(q1) * norm(q2))))


def quat_angle_precise(q1, q2):
    """Same angle as quat_angle_spec, but accurate near zero (acos loses half the digits there)."""
    q1 = [c / norm(q1) for c in q1]
    q2 = [c / norm(q2) for c in q2]
    s = 1.0 if dot(q1, q2) >= 0 else -1.0
    diff = norm([a - s * b for a, b in zip(q1, q2)])
    summ = norm([a + s * b for a, b in zip(q1, q2)])
    return 4 * math.atan2(diff, summ)


def random_unit_quat(rng):
    q = [rng.gauss(0, 1) for _ in range(4)]
    n = norm(q)
    return tuple(c / n for c in q)


def random_vec(rng, scale):
    return tuple(rng.uniform(-scale, scale) for _ in range(3))


# ---------------------------------------------------------------------------------------------------------------
# Vector loading
# ---------------------------------------------------------------------------------------------------------------

def physics_files():
    return sorted((VECTORS / "physics").glob("*.json"))


def to_params(p):
    return zgc.DroneParams(mass=p["mass"], gravity=tuple(p["gravity"]), drag_coefficient=p["drag_coefficient"],
                           air_density=p["air_density"], reference_area=p["reference_area"],
                           ground_z=p["ground_z"], auto_level_strength=p["auto_level_strength"],
                           angle_limit=p["angle_limit"])


def to_state(s):
    return zgc.DroneState(tuple(s["position"]), tuple(s["velocity"]), tuple(s["orientation"]))


def to_commands(c):
    return zgc.Commands(thrust=float(c["thrust"]), pitch_rate=float(c["pitch_rate"]),
                        roll_rate=float(c["roll_rate"]), yaw_rate=float(c["yaw_rate"]))


def state_errors(got, want):
    """Errors of state ``got`` against recorded step ``want``: {quantity: (absolute, fraction of tolerance)}."""
    dp = norm(sub(got.position, want["position"]))
    dv = norm(sub(got.velocity, want["velocity"]))
    dq = quat_angle_precise(got.orientation, want["orientation"])
    return {
        "position": (dp, dp / (POS_TOL * (1 + norm(want["position"])))),
        "velocity": (dv, dv / (VEL_TOL * (1 + norm(want["velocity"])))),
        "orientation": (dq, dq / ORI_TOL),
    }


def record_worst(file, check, i, errors):
    slot = WORST.setdefault(file, {}).setdefault(check, {})
    for quantity, (err, ratio) in errors.items():
        if quantity not in slot or ratio > slot[quantity][1]:
            slot[quantity] = (err, ratio, i)


# ---------------------------------------------------------------------------------------------------------------
# Golden vectors
# ---------------------------------------------------------------------------------------------------------------

class PhysicsVectors(unittest.TestCase):
    """The recorded flights in vectors/physics, as a rollout and as independent single steps."""

    def check(self, check_name, one_step):
        files = physics_files()
        self.assertTrue(files, f"no physics vectors in {VECTORS / 'physics'}")
        for path in files:
            with self.subTest(file=path.name):
                data = json.loads(path.read_text())
                params, dt = to_params(data["params"]), data["dt"]
                state = to_state(data["initial"])
                first_failure = None
                for i, rec in enumerate(data["steps"]):
                    start = (to_state(data["steps"][i - 1]) if i else to_state(data["initial"])) if one_step else state
                    state = zgc.step(start, to_commands(rec["commands"]), params, dt)
                    errors = state_errors(state, rec)
                    record_worst(path.stem, check_name, i, errors)
                    if first_failure is None and any(ratio > 1 for _, ratio in errors.values()):
                        first_failure = (i, errors)
                if first_failure:
                    i, errors = first_failure
                    detail = ", ".join(f"{k} {e:.3g} ({r:.0%} of tol)" for k, (e, r) in errors.items())
                    self.fail(f"{path.name}: {check_name} first exceeds tolerance at step {i}: {detail}")

    def test_rollout(self):
        self.check("rollout", one_step=False)

    def test_one_step(self):
        self.check("one_step", one_step=True)


class RatesVectors(unittest.TestCase):
    """vectors/rates/rates.json: each sample puts one raw position on all four sticks."""

    def test_rates(self):
        data = json.loads((VECTORS / "rates" / "rates.json").read_text())
        self.assertTrue(data["cases"])
        for case in data["cases"]:
            cfg = {k: v for k, v in case["settings"].items() if k != "name"}
            settings = zgc.StickSettings(**cfg)
            name = case["settings"]["name"]
            worst = (0.0, 0.0, None)
            for sample in case["samples"]:
                x = sample["stick"]
                cmd = zgc.sticks_to_commands(zgc.Sticks(throttle=x, yaw=x, pitch=x, roll=x), settings)
                got = {"throttle": cmd.thrust, "yaw": cmd.yaw_rate, "pitch": cmd.pitch_rate, "roll": cmd.roll_rate}
                for axis, value in got.items():
                    want = sample[axis]
                    err = abs(value - want)
                    ratio = err / (RATE_TOL * (1 + abs(want)))
                    if ratio > worst[1]:
                        worst = (err, ratio, f"{axis} @ {x:g}")
                    with self.subTest(case=name, stick=x, axis=axis):
                        self.assertLessEqual(ratio, 1.0, f"got {value!r}, want {want!r}")
            WORST.setdefault("rates", {}).setdefault("rates", {})[name] = worst

    def test_defaults_and_flight_modes(self):
        """StickSettings defaults and flight_mode_params, straight from the tables in spec/rates.md."""
        s = zgc.StickSettings()
        self.assertEqual(s.mode, "ACRO")
        self.assertEqual(s.invert, {"throttle": True, "yaw": True, "pitch": False, "roll": False})
        self.assertEqual(s.deadzone, {axis: 0.1 for axis in ("throttle", "yaw", "pitch", "roll")})
        self.assertTrue(s.throttle_centered)
        self.assertEqual(s.max_thrust, 30.0)
        for axis in ("yaw", "pitch", "roll"):
            self.assertAlmostEqual(s.center_rate[axis], math.radians(145), places=12)
            self.assertAlmostEqual(s.max_rate[axis], math.radians(533), places=12)
            self.assertEqual(s.expo[axis], 0.5)
        self.assertAlmostEqual(s.auto_level_strength, 0.2)
        self.assertAlmostEqual(s.angle_limit, math.radians(60), places=12)
        for mode, want in (("ACRO", (0.0, None)), ("3D", (0.0, None)),
                           ("HORIZON", (0.35, None)), ("ANGLE", (0.35, 0.7))):
            with self.subTest(mode=mode):
                got = zgc.flight_mode_params(zgc.StickSettings(mode=mode, auto_level_strength=0.35, angle_limit=0.7))
                self.assertEqual(tuple(got), want)

    def test_rate_curve_ends(self):
        """At full stick the rate is exactly ±max_rate, near the center its slope is center_rate."""
        for c, m, e in ((2.5, 9.3, 0.5), (3.5, 3.5, 0.0), (10.0, 5.0, 1.0), (1.0, 20.0, 0.73)):
            with self.subTest(center=c, max=m, expo=e):
                self.assertAlmostEqual(zgc.actual_rate(1.0, c, m, e), m, places=12)
                self.assertAlmostEqual(zgc.actual_rate(-1.0, c, m, e), -m, places=12)
                self.assertEqual(zgc.actual_rate(0.0, c, m, e), 0.0)
                # The shaped term grows like |x|^(1+expo), so the slope converges to center_rate only as h^expo.
                h = 1e-12
                if e > 0:  # with expo 0 the shaped term is linear too, so the slope is max_rate, not center_rate
                    self.assertAlmostEqual(zgc.actual_rate(h, c, m, e) / h, c, places=4)


# ---------------------------------------------------------------------------------------------------------------
# Extra properties from the end of spec/physics.md
# ---------------------------------------------------------------------------------------------------------------

class PhysicsProperties(unittest.TestCase):
    """Properties the vectors can't pin down on their own."""

    def test_dt_zero(self):
        """dt = 0 returns the input state, even with leveling, angle limit and ground on (state within limits)."""
        rng = random.Random(1)
        params = zgc.DroneParams(auto_level_strength=0.5, angle_limit=1.0, ground_z=-50.0)
        for _ in range(200):
            e = (rng.uniform(-0.9, 0.9), rng.uniform(-0.9, 0.9), rng.uniform(-3, 3))
            state = zgc.DroneState(random_vec(rng, 40), random_vec(rng, 30), zgc.quat_from_euler_xyz(e))
            cmd = zgc.Commands(rng.uniform(-30, 30), *random_vec(rng, 10))
            out = zgc.step(state, cmd, params, 0.0)
            self.assertEqual(tuple(out.position), tuple(state.position))
            self.assertEqual(tuple(out.velocity), tuple(state.velocity))
            self.assertLess(quat_angle_precise(out.orientation, state.orientation), 1e-14)

    def test_no_drag_kinematics(self):
        """air_density 0, no rotation, no ground: exact semi-implicit Euler with constant acceleration."""
        rng = random.Random(2)
        dt = 1 / 60
        for _ in range(20):
            g = random_vec(rng, 12)
            params = zgc.DroneParams(mass=rng.uniform(0.2, 3), gravity=g, air_density=0.0)
            q = random_unit_quat(rng)
            thrust = rng.uniform(-30, 30)
            up = rotate(q, (0.0, 0.0, 1.0))
            acc = [g[i] + thrust / params.mass * up[i] for i in range(3)]
            state = zgc.DroneState((0, 0, 0), (0, 0, 0), q)
            n = 300
            for _ in range(n):
                state = zgc.step(state, zgc.Commands(thrust=thrust), params, dt)
            want_v = [n * dt * a for a in acc]
            want_p = [dt * dt * a * n * (n + 1) / 2 for a in acc]  # p_n = sum over k of v_k·dt, v_k = k·dt·a
            self.assertLess(norm(sub(state.velocity, want_v)), 1e-11 * (1 + norm(want_v)))
            self.assertLess(norm(sub(state.position, want_p)), 1e-11 * (1 + norm(want_p)))
            self.assertLess(quat_angle_precise(state.orientation, q), 1e-12)

    def test_terminal_speed(self):
        """Free fall approaches sqrt(2·m·|g| / (rho·Cd·A)) from below and never exceeds it, at any dt."""
        cases = [zgc.DroneParams(), zgc.DroneParams(mass=1.2, gravity=(0, 0, -3.7), drag_coefficient=1.1,
                                                     air_density=0.5, reference_area=0.06),
                 zgc.DroneParams(gravity=(3.0, -4.0, 1.5))]
        for params in cases:
            g = norm(params.gravity)
            vt = math.sqrt(2 * params.mass * g / (params.air_density * params.drag_coefficient
                                                  * params.reference_area))
            for dt in (1e-3, 1 / 60, 0.1, 1.0, 10.0):
                with self.subTest(params=params, dt=dt):
                    state = zgc.DroneState((0, 0, 0), (0, 0, 0), (1, 0, 0, 0))
                    speed = 0.0
                    for _ in range(int(60 / dt) + 50):
                        state = zgc.step(state, zgc.Commands(), params, dt)
                        new_speed = norm(state.velocity)
                        self.assertLessEqual(new_speed, vt * (1 + 1e-12))
                        self.assertGreaterEqual(new_speed, speed * (1 - 1e-12))  # approaches monotonically
                        speed = new_speed
                    # Gravity is added before drag, so the settled speed u solves u·(u + |g|·dt) = vt²: it sits
                    # below vt by less than one step of gravity, and reaches vt as dt shrinks.
                    settled = (-g * dt + math.sqrt((g * dt) ** 2 + 4 * vt * vt)) / 2
                    self.assertAlmostEqual(speed, settled, delta=1e-9 * vt)
                    self.assertLess(vt - speed, g * dt)
        self.assertAlmostEqual(math.sqrt(2 * 0.5 * 9.81 / (1.225 * 0.8 * 0.04)), 15.82, delta=0.01)

    def test_drag_never_flips(self):
        """Drag only shrinks v along its own direction, however large dt or the air density gets."""
        rng = random.Random(3)
        for _ in range(300):
            params = zgc.DroneParams(gravity=(0, 0, 0), air_density=10 ** rng.uniform(-3, 4))
            v = [c * 10 ** rng.uniform(-3, 6) for c in random_unit_quat(rng)[:3]]
            dt = 10 ** rng.uniform(-3, 12)
            out = zgc.step(zgc.DroneState((0, 0, 0), v, random_unit_quat(rng)), zgc.Commands(), params, dt)
            w = out.velocity
            self.assertGreater(dot(w, v), 0.0)
            self.assertLessEqual(norm(w), norm(v))
            self.assertLess(norm(cross(w, v)), 1e-12 * norm(w) * norm(v))

    def test_euler_round_trip(self):
        """euler_xyz then quat_from_euler_xyz gives back the same rotation, including near gimbal lock."""
        rng = random.Random(4)
        cases = [(random_unit_quat(rng), 1e-12) for _ in range(2000)]
        for gap in (0.0, 1e-12, 1e-9, 1e-7, 1e-6, 2e-6, 1e-5, 1e-3):
            for sign in (1, -1):
                for _ in range(100):
                    e = (rng.uniform(-math.pi, math.pi), sign * (math.pi / 2 - gap), rng.uniform(-math.pi, math.pi))
                    # Inside the lock branch (cy below ~1.9e-6) the reading drops a twist of order cy.
                    cases.append((zgc.quat_from_euler_xyz(e), 1e-5 if gap < 3e-6 else 1e-9))
        worst = 0.0
        for q, tol in cases:
            back = zgc.quat_from_euler_xyz(zgc.euler_xyz(q))
            err = quat_angle_precise(q, back)
            worst = max(worst, err if tol > 1e-9 else 0.0)
            self.assertLess(err, tol, f"q={q} -> e={zgc.euler_xyz(q)}")
        # Also the axis conventions: R = Rz(ez)·Ry(ey)·Rx(ex), so a pure angle comes back on its own axis.
        for i, axis in enumerate(((1, 0, 0), (0, 1, 0), (0, 0, 1))):
            angle = 0.4
            q = (math.cos(angle / 2), *[math.sin(angle / 2) * c for c in axis])
            e = zgc.euler_xyz(q)
            for j in range(3):
                self.assertAlmostEqual(e[j], angle if j == i else 0.0, places=12)

    def test_euler_branch_choice(self):
        """euler_xyz picks the solution with the smaller |ex|+|ey|+|ez|, as the spec requires.

        The recorded flights never reach an orientation where the second solution wins, so only this test pins it.
        """
        # Upside down and yawed backwards: (3, 0.1, 3) and (3 - pi, pi - 0.1, 3 - pi) are the same rotation,
        # and the second has the smaller sum.
        e = zgc.euler_xyz(zgc.quat_from_euler_xyz((3.0, 0.1, 3.0)))
        for got, want in zip(e, (3.0 - math.pi, math.pi - 0.1, 3.0 - math.pi)):
            self.assertAlmostEqual(got, want, places=12)
        # A plain tilt keeps the first solution.
        e = zgc.euler_xyz(zgc.quat_from_euler_xyz((0.5, -0.3, 1.2)))
        for got, want in zip(e, (0.5, -0.3, 1.2)):
            self.assertAlmostEqual(got, want, places=12)

    def test_rotation_covariance(self):
        """Rotating the whole problem about the origin rotates the result (leveling, limit and ground off)."""
        rng = random.Random(5)
        dt = 1 / 60
        params = zgc.DroneParams()
        for _ in range(20):
            rot = random_unit_quat(rng)
            g = random_vec(rng, 12)
            p0, v0, q0 = random_vec(rng, 20), random_vec(rng, 15), random_unit_quat(rng)
            plain = zgc.DroneState(p0, v0, q0)
            turned = zgc.DroneState(rotate(rot, p0), rotate(rot, v0), qmul(rot, q0))
            p_plain = zgc.DroneParams(gravity=g, mass=params.mass)
            p_turned = zgc.DroneParams(gravity=rotate(rot, g), mass=params.mass)
            for _ in range(120):
                cmd = zgc.Commands(rng.uniform(-30, 30), *random_vec(rng, 9))
                plain = zgc.step(plain, cmd, p_plain, dt)
                turned = zgc.step(turned, cmd, p_turned, dt)
            self.assertLess(norm(sub(turned.position, rotate(rot, plain.position))), 1e-9 * (1 + norm(plain.position)))
            self.assertLess(norm(sub(turned.velocity, rotate(rot, plain.velocity))), 1e-9 * (1 + norm(plain.velocity)))
            self.assertLess(quat_angle_precise(turned.orientation, qmul(rot, plain.orientation)), 1e-9)


# ---------------------------------------------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------------------------------------------

def print_summary():
    """Worst error per vector file: absolute value, then its share of the tolerance in parentheses."""
    print(f"\nWorst errors ({IMPL_NAME} implementation, Python {sys.version.split()[0]}); "
          f"(n%) = share of the tolerance, @i = step")
    short = {"position": "p", "velocity": "v", "orientation": "q"}
    for file in sorted(k for k in WORST if k != "rates"):
        parts = []
        for check in ("rollout", "one_step"):
            slot = WORST[file].get(check, {})
            cells = " ".join(f"{short[k]} {e:.1e} ({r * 100:.2g}%) @{i}" for k, (e, r, i) in slot.items())
            parts.append(f"{check}: {cells}")
        print(f"  {file:<16} " + "  |  ".join(parts))
    if "rates" in WORST:
        overall = max(WORST["rates"]["rates"].items(), key=lambda kv: kv[1][1])
        name, (e, r, where) = overall
        print(f"  {'rates':<16} {len(WORST['rates']['rates'])} cases, worst {e:.1e} ({r * 100:.2g}%) in {name}, {where}")


if __name__ == "__main__":
    result = unittest.main(argv=sys.argv[:1] + sys.argv[1:], exit=False, verbosity=2).result
    print_summary()
    sys.exit(0 if result.wasSuccessful() else 1)
