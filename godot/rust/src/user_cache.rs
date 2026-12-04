//! Writable derived-catalog cache, outside the shipped data tree.
use std::path::PathBuf;

use godot::classes::ProjectSettings;
use godot::obj::Singleton;

pub(crate) fn directory() -> PathBuf {
    PathBuf::from(
        ProjectSettings::singleton()
            .globalize_path("user://cache")
            .to_string(),
    )
}
