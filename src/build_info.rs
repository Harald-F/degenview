//! Which app and build this is, for the About page, crash reports, the updater and iCloud.
//! Constants only, so any layer can name the build without depending on the code that uses it.

/// The app's version, as `Cargo.toml` states it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The commit this build came from (`-dirty` when it had uncommitted changes), set by `build.rs`.
/// Shown in Settings ▸ About and crash reports for bug reports; nothing else reads it.
pub const BUILD_ID: &str = env!("DEGENVIEW_BUILD_ID");
/// The window's application id (Wayland `app_id`, X11 class): what a Linux launcher or taskbar
/// matches to the `.desktop` file, and so to its icon. Windows notifications use it as the
/// AppUserModelID. Permanent; see `docs/flatpak.md`. This fork has an id of its own, so that on
/// Windows it runs beside an installed DegenView without taking over its notifications.
pub const APP_ID: &str = "es.nico.degenview.mods";
/// The PNG of the app icon with its corners rounded, shared by the window icon and Windows
/// notifications.
#[cfg(not(target_os = "macos"))]
pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/brand/DegenView-512-rounded.png");
/// Whether this build looks for new releases. Off in this fork: the updater only knows the releases
/// of degenview/degenview, and installing one would replace this build and its changes.
pub const LOOKS_FOR_UPDATES: bool = false;
/// The CloudKit container iCloud Sync uses, as the signed entitlements name it.
pub const ICLOUD_CONTAINER: &str = "iCloud.es.nico.degenview";

#[cfg(test)]
mod tests {
    #[test]
    fn the_build_id_is_one_word() {
        assert!(!super::BUILD_ID.is_empty());
        assert!(!super::BUILD_ID.contains(char::is_whitespace));
    }
}
