use std::path::PathBuf;

use neothesia_core::utils::resources;
use winit::{
    event_loop::EventLoop,
    platform::android::{EventLoopBuilderExtAndroid, activity::AndroidApp},
};

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("Neothesia")
            .with_max_level(log::LevelFilter::Info),
    );
    if let Some(dir) = app.internal_data_path() {
        if let Err(err) = install_soundfont(&app, &dir) {
            log::warn!("Could not install default SoundFont: {err}");
        }
        resources::set_android_data_dir(dir);
    }
    let event_loop = EventLoop::with_user_event()
        .with_android_app(app)
        .build()
        .unwrap();
    crate::run_app(event_loop);
}

fn install_soundfont(app: &AndroidApp, dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("default.sf2");
    if !path.exists() {
        let mut asset = app
            .asset_manager()
            .open(c"default.sf2")
            .ok_or(std::io::ErrorKind::NotFound)?;
        let tmp = dir.join("default.sf2.tmp");
        std::io::copy(&mut asset, &mut std::fs::File::create(&tmp)?)?;
        std::fs::rename(tmp, path)?;
    }
    Ok(())
}

// Until the system document picker is wired up, exercise playback with the
// repository's sample rather than treating Android content URIs as file paths.
pub async fn pick_midi(_: Option<PathBuf>) -> Option<PathBuf> {
    let path = resources::android_data_dir()?.join("test.mid");
    std::fs::write(&path, include_bytes!("../../../test.mid")).ok()?;
    Some(path)
}

pub async fn recording_path(_: Option<PathBuf>) -> Option<PathBuf> {
    let dir = resources::android_data_dir()?;
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(dir.join(format!("freeplay-{}.mid", time.as_millis())))
}
