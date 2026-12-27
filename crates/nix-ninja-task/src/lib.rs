pub mod derived_file;
pub mod patchelf;
pub mod prelude;
pub mod start;

use std::path::Path;

/// A cmake custom-target stamp: an extensionless output under `CMakeFiles/`.
///
/// cmake's ninja generator names one per `add_custom_target`, and no command
/// writes it. An edge declaring one is a custom target, and the task creates
/// an empty file for any of its outputs the command left unwritten. The
/// driver asks the same question to decide which of those outputs it must
/// mark required, so the two sides share this predicate.
pub fn is_custom_target_stamp(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str() == "CMakeFiles") && p.extension().is_none()
}
