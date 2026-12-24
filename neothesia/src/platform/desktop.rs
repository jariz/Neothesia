use std::path::PathBuf;

#[derive(Clone)]
pub struct Documents;

impl Documents {
    pub fn new(_: &winit::event_loop::ActiveEventLoop) -> Self {
        Self
    }

    pub async fn pick_midi(self, dir: Option<PathBuf>) -> anyhow::Result<Option<PathBuf>> {
        let mut dialog =
            rfd::AsyncFileDialog::new().add_filter("midi", &["mid", "midi", "MID", "MIDI"]);
        if let Some(dir) = dir {
            dialog = dialog.set_directory(dir);
        }
        Ok(dialog.pick_file().await.map(|file| file.path().to_owned()))
    }

    pub async fn pick_soundfont(self) -> anyhow::Result<Option<PathBuf>> {
        Ok(rfd::AsyncFileDialog::new()
            .add_filter("SoundFont2", &["sf2"])
            .pick_file()
            .await
            .map(|file| file.path().to_owned()))
    }

    pub async fn save_recording(
        self,
        dir: Option<PathBuf>,
        smf: midi_file::midly::Smf<'static>,
    ) -> anyhow::Result<Option<PathBuf>> {
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("midi", &["mid", "midi"])
            .set_file_name("freeplay-recording.mid");
        if let Some(dir) = dir {
            dialog = dialog.set_directory(dir);
        }
        let Some(file) = dialog.save_file().await else {
            return Ok(None);
        };
        smf.save(file.path())?;
        Ok(Some(file.path().to_owned()))
    }
}
