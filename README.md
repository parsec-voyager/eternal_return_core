# Eternal Return Core

The shared engine behind Eternal Return: the math that doesn't depend on Blender or any game engine, written
once and used by both. Blender loads it as a Python wheel (from the Eternal Return add-on); a Godot front end
will load the same core as an extension.

First modules:
- **Physics:** the drone's flight model as one pure `step(state, commands, params, dt)`, in float64 ([spec/physics.md](spec/physics.md)).
- **Rates:** raw stick positions to thrust and rotation rates ([spec/rates.md](spec/rates.md)).

Later: the exact-math modules (tilings, substitution rules, fixed-point sphere charts).

## Layout

- `spec/`: what the core does, as math. The implementations are written from this.
- `vectors/`: golden test vectors recorded from the add-on's current behavior ([spec/vectors.md](spec/vectors.md)).
- `python/`: the pure-Python reference implementation and the vector tests. It's the readable spec in code, and the
  fallback when no compiled wheel is available.
- `tools/`: scripts that record the vectors by driving the add-on in headless Blender.

## Tests

```
python3 -I python/tests/test_vectors.py
```

## Wheels

GitHub Actions ([.github/workflows/wheels.yml](.github/workflows/wheels.yml)) builds and tests an abi3 wheel on
every platform Blender 5.2 ships for: macos-arm64, windows-x64, windows-arm64 and linux-x64 (manylinux_2_28). Each
run keeps the wheels as artifacts, and a `v*` tag publishes them as a release.

## License

MIT, see [LICENSE](LICENSE).

## How it was written

The core is a clean-room rewrite. The behavior was measured from the outside (`tools/`) and written up in `spec/`;
the implementations were written from `spec/` and `vectors/` alone, without access to the original add-on's code.
