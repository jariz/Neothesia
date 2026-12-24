use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use anyhow::{Result, anyhow};
use jni::{
    JavaVM, jni_sig, jni_str,
    objects::{JObject, JString},
    refs::Global,
};
use neothesia_core::utils::resources;
use winit::{
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    platform::android::{
        ActiveEventLoopExtAndroid, EventLoopBuilderExtAndroid, activity::AndroidApp,
    },
};

static EVENTS: OnceLock<EventLoopProxy<crate::NeothesiaEvent>> = OnceLock::new();

#[unsafe(no_mangle)]
extern "system" fn Java_com_github_polymeilex_neothesia_NeothesiaActivity_requestBack(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
) {
    if let Some(proxy) = EVENTS.get() {
        let _ = proxy.send_event(crate::NeothesiaEvent::Back);
    }
}

pub fn move_to_background(event_loop: &ActiveEventLoop) -> Result<()> {
    let app = event_loop.android_app();
    JavaVM::singleton()?.attach_current_thread(|env| {
        let raw = app.activity_as_ptr() as jni::sys::jobject;
        // SAFETY: the active event loop keeps the Activity's global reference alive.
        let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
        env.call_method(
            activity.as_ref(),
            jni_str!("moveTaskToBack"),
            jni_sig!("(Z)Z"),
            &[true.into()],
        )?;
        Ok(())
    })
}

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
    let _ = EVENTS.set(event_loop.create_proxy());
    crate::run_app(event_loop);
}

fn install_soundfont(app: &AndroidApp, dir: &Path) -> std::io::Result<()> {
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

#[derive(Clone)]
pub struct Documents(AndroidApp);

enum Request {
    Midi,
    SoundFont,
    Recording(midi_file::midly::Smf<'static>),
}

impl Documents {
    pub fn new(event_loop: &ActiveEventLoop) -> Self {
        Self(event_loop.android_app().clone())
    }

    pub async fn pick_midi(self, _: Option<PathBuf>) -> Result<Option<PathBuf>> {
        self.request(Request::Midi).await
    }

    pub async fn pick_soundfont(self) -> Result<Option<PathBuf>> {
        self.request(Request::SoundFont).await
    }

    pub async fn save_recording(
        self,
        _: Option<PathBuf>,
        smf: midi_file::midly::Smf<'static>,
    ) -> Result<Option<PathBuf>> {
        self.request(Request::Recording(smf)).await
    }

    async fn request(self, request: Request) -> Result<Option<PathBuf>> {
        crate::utils::task::thread::spawn("document-picker".into(), move || match request {
            Request::Midi => self.pick_document("midi", &[]),
            Request::SoundFont => {
                let Some(path) = self.pick_document("sf2", &[])? else {
                    return Ok(None);
                };
                // Validate before replacing the working synth configuration.
                oxisynth::SoundFont::load(&mut std::fs::File::open(&path)?)?;
                Ok(Some(path))
            }
            Request::Recording(smf) => {
                let mut bytes = Vec::new();
                smf.write_std(&mut bytes)?;
                self.pick_document("recording", &bytes)
            }
        })
        .join()
        .await
        .map_err(|_| anyhow!("Document worker failed"))?
    }

    fn pick_document(&self, kind: &str, bytes: &[u8]) -> Result<Option<PathBuf>> {
        JavaVM::singleton()?.attach_current_thread(|env| {
            let raw = self.0.activity_as_ptr() as jni::sys::jobject;
            // SAFETY: AndroidApp owns the global activity reference for the duration of this call.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
            let kind = env.new_string(kind)?;
            let recording = env.byte_array_from_slice(bytes)?;
            let result = env
                .call_method(
                    activity.as_ref(),
                    jni_str!("pickDocument"),
                    jni_sig!("(Ljava/lang/String;[B)Ljava/lang/String;"),
                    &[(&kind).into(), (&recording).into()],
                )?
                .l()?;
            if result.is_null() {
                return Ok(None);
            }
            Ok(Some(
                env.cast_local::<JString>(result)?
                    .try_to_string(env)?
                    .into(),
            ))
        })
    }
}

// Each import gets a fresh directory, so even a failed import with the same
// filename cannot overwrite the previous selection.
pub fn clean_imports(config: &crate::config::Config) {
    let Some(dir) = resources::android_data_dir() else {
        return;
    };
    for (kind, selected) in [
        ("midi", config.last_opened_song().cloned()),
        ("sf2", config.soundfont_path()),
    ] {
        let Ok(entries) = std::fs::read_dir(dir.join("imports").join(kind)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with("import-")
                && Some(path.as_path()) != selected.as_deref().and_then(Path::parent)
                && let Err(err) = std::fs::remove_dir_all(&path)
            {
                log::warn!("Failed to remove old import: {err}");
            }
        }
    }
}
