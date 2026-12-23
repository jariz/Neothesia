use std::path::PathBuf;

pub async fn pick_midi(dir: Option<PathBuf>) -> Option<PathBuf> {
    let mut dialog =
        rfd::AsyncFileDialog::new().add_filter("midi", &["mid", "midi", "MID", "MIDI"]);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_file().await.map(|file| file.path().to_owned())
}

pub async fn pick_soundfont() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .add_filter("SoundFont2", &["sf2"])
        .pick_file()
        .await
        .map(|file| file.path().to_owned())
}

pub async fn recording_path(dir: Option<PathBuf>) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .add_filter("midi", &["mid", "midi"])
        .set_file_name("freeplay-recording.mid");
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file().await.map(|file| file.path().to_owned())
}
