//! What the engine's tests share: where the recorded vectors are.

use std::path::PathBuf;

/// A file of the recorded vectors (vectors/engine/name): the repo's, or under the folder ERC_VECTORS names (the
/// tests run on another machine than the one that built them: an Android device over adb, timed against this one)
pub fn vectors(name: &str) -> PathBuf {
    match std::env::var_os("ERC_VECTORS") {
        Some(folder) => PathBuf::from(folder).join("engine").join(name),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vectors/engine").join(name),
    }
}
