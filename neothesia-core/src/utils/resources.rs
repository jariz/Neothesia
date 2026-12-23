use std::path::PathBuf;

#[cfg(target_os = "android")]
static ANDROID_DATA: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn set_android_data_dir(dir: PathBuf) {
    let _ = ANDROID_DATA.set(dir);
}

#[cfg(target_os = "android")]
pub fn android_data_dir() -> Option<&'static std::path::Path> {
    ANDROID_DATA.get().map(PathBuf::as_path)
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
fn xdg_config() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .map(|p| p.join("neothesia"))
        .or_else(|| home().map(|h| h.join(".config").join("neothesia")))
}

pub fn default_sf2() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    return Some(android_data_dir()?.join("default.sf2")).filter(|p| p.exists());

    #[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
    {
        if let Some(path) = xdg_config().map(|p| p.join("default.sf2"))
            && path.exists()
        {
            return Some(path);
        }

        // <prefix>/bin/neothesia -> <prefix>/share/neothesia/default.sf2
        if let Some(path) = std::env::current_exe().ok().and_then(|exe_path| {
            exe_path
                .parent()
                .and_then(|path| path.parent())
                .map(|pfx_path| pfx_path.join("share").join("neothesia").join("default.sf2"))
        }) && path.exists()
        {
            return Some(path);
        }

        let flatpak = PathBuf::from("/app/share/neothesia/default.sf2");
        if flatpak.exists() {
            return Some(flatpak);
        }

        // Support `cargo run` from a checkout, where the SoundFont has not
        // been installed into the executable's prefix yet.
        let development = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("default.sf2");
        development.exists().then_some(development)
    }

    #[cfg(target_os = "windows")]
    return exe_dir_file("default.sf2").filter(|path| path.exists());

    #[cfg(target_os = "macos")]
    return bundled_resource_path("default", "sf2").map(PathBuf::from);
}

pub fn settings_ron() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    return Some(android_data_dir()?.join("settings.ron"));

    #[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
    return xdg_config().map(|p| p.join("settings.ron"));

    #[cfg(target_os = "windows")]
    return exe_dir_file("settings.ron");

    #[cfg(target_os = "macos")]
    return bundled_resource_path("settings", "ron").map(PathBuf::from);
}

/// File next to the executable
#[cfg(target_os = "windows")]
fn exe_dir_file(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

#[cfg(target_os = "macos")]
fn bundled_resource_path(name: &str, extension: &str) -> Option<String> {
    use objc2_foundation::{NSBundle, NSString};

    let bundle = NSBundle::mainBundle();
    let name = NSString::from_str(name);
    let ext = NSString::from_str(extension);
    let path = bundle.pathForResource_ofType(Some(&name), Some(&ext))?;

    Some(path.to_string())
}
