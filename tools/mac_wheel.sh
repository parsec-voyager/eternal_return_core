#!/bin/zsh
# mac_wheel.sh <tag> [--no-tests] [--no-upload]: the Mac's Python wheel for a release, built and tested on this Mac and
# attached to the tag's GitHub release, in place of CI's macOS job (.github/workflows/wheels.yml, whose header says
# why: GitHub's macOS runners are a fixed pool of real Macs, and on 10 December 2026 the job waited 15 minutes for one
# and was cancelled five times, a release skipped with it). What that job did, here:
#   the Rust tests (cargo test --release --no-fail-fast) and the Python reference's
#   the wheel (maturin build --release, aarch64-apple-darwin, floor macOS 11 as CI's: macosx_11_0_arm64, abi3)
#   the wheel's own tests (its _native module unpacked over a copy of python/, under Blender's Python 3.13)
#   the wheel attached to the release, once CI's release job has made it from the other platforms' wheels
# The checkout must be the tag's commit with nothing changed in what the wheel is built from. --no-tests skips the Rust
# tests (run already for this commit), --no-upload stops after the wheel's own tests (the wheel in target/wheels).
#   tools/mac_wheel.sh v0.25.0
# Needs maturin (cargo install maturin --locked), gh (logged in) and Blender (BLENDER_PYTHON names another Python 3.13).
set -e
tag=${1:?the release tag, as v0.25.0}
shift
tests=1 upload=1
for option in "$@"; do
  case $option in
    --no-tests) tests=0;;
    --no-upload) upload=0;;
    *) print -u2 "mac_wheel.sh: no option $option"; exit 2;;
  esac
done
here=${0:A:h:h}
cd $here
python=${BLENDER_PYTHON:-$(ls /Applications/Blender.app/Contents/Resources/*/python/bin/python3.13 | head -1)}
version=${tag#v}

# The tag's commit, unchanged where the wheel comes from
[[ $(git rev-parse HEAD) == $(git rev-parse "$tag^{commit}") ]] || { print -u2 "mac_wheel.sh: the checkout isn't at $tag"; exit 1; }
[[ -z $(git status --porcelain -- crates python Cargo.toml Cargo.lock pyproject.toml vectors) ]] \
  || { print -u2 "mac_wheel.sh: changes in the checkout (crates, python, vectors, Cargo.*, pyproject.toml): not $tag's wheel"; exit 1; }
grep -q "^version = \"$version\"" pyproject.toml || { print -u2 "mac_wheel.sh: pyproject.toml isn't version $version"; exit 1; }

if (( tests )); then
  print "mac_wheel: the Rust tests"
  cargo test --release --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked|^error" | sort | uniq -c | tail -5
  (( ${pipestatus[1]} == 0 )) || { print -u2 "mac_wheel.sh: the Rust tests failed"; exit 1; }
fi
print "mac_wheel: the Python reference's tests"
ERC_IMPL=reference $python -I python/tests/test_vectors.py | tail -1

print "mac_wheel: the wheel"
rm -rf target/wheels
MACOSX_DEPLOYMENT_TARGET=11.0 maturin build --release --target aarch64-apple-darwin --interpreter $python --out target/wheels 2>&1 | tail -2
wheel=(target/wheels/eternal_return_core-$version-*-macosx_11_0_arm64.whl(N))
(( ${#wheel} == 1 )) || { print -u2 "mac_wheel.sh: no wheel of $version for macosx_11_0_arm64 in target/wheels: $(ls target/wheels)"; exit 1; }
wheel=${wheel[1]}

# The wheel's own tests: its _native module over a copy of python/ (the test scripts import the package from beside
# them; CI unpacks over python/ itself, which here would leave the checkout's own build replaced)
print "mac_wheel: the wheel's tests ($wheel:t)"
scratch=$(mktemp -d)
cp -R python $scratch/python
rm -f $scratch/python/eternal_return_core/_native*.so
$python -m zipfile -e $wheel $scratch/python/
cp -R vectors $scratch/vectors
ERC_IMPL=native $python -I $scratch/python/tests/test_vectors.py | tail -1
$python -I $scratch/python/tests/test_engine.py | tail -1
rm -rf "${scratch:?}"

if (( ! upload )); then
  print "mac_wheel: built and tested, not attached (--no-upload): $wheel"
  exit 0
fi
# CI's release job makes the release once the other platforms' wheels are built and tested (some 20 minutes after the
# tag is pushed): waited for, up to an hour
print "mac_wheel: waiting for the release $tag"
for minute in {1..60}; do
  gh release view $tag --json tagName >/dev/null 2>&1 && break
  sleep 60
done
gh release view $tag --json tagName >/dev/null 2>&1 || { print -u2 "mac_wheel.sh: no release $tag after an hour: the wheel is $wheel"; exit 1; }
if gh release view $tag --json assets -q '.assets[].name' | grep -qx "$wheel:t"; then
  print "mac_wheel: the release has $wheel:t already"
else
  gh release upload $tag $wheel
fi
print "mac_wheel: $tag's wheels: $(gh release view $tag --json assets -q '[.assets[].name] | join(" ")')"
