use std::path::{Path, PathBuf};

use crate::{
    context::Context,
    scene::menu_scene::{MsgFn, import_file},
    song::Song,
    utils::BoxFuture,
};

use super::UiState;

pub fn open_midi_file_picker(data: &mut UiState, ctx: &Context) -> BoxFuture<MsgFn> {
    let dir = ctx
        .config
        .last_opened_song()
        .and_then(|song| song.parent())
        .map(Path::to_path_buf);

    let documents = ctx.documents.clone();
    import_file(
        data,
        async move {
            let Some(path) = documents.pick_midi(dir).await? else {
                return Ok(None);
            };
            load_midi_file(path).await
        },
        on_midi_file_loaded,
    )
}

pub fn open_midi_file(data: &mut UiState, path: PathBuf) -> BoxFuture<MsgFn> {
    import_file(data, load_midi_file(path), on_midi_file_loaded)
}

pub fn is_midi_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi"))
}

fn on_midi_file_loaded(
    (midi, path): (midi_file::MidiFile, PathBuf),
    data: &mut UiState,
    ctx: &mut Context,
) {
    ctx.config.set_last_opened_song(Some(path));
    data.song = Some(Song::new(midi));
}

async fn load_midi_file(path: PathBuf) -> anyhow::Result<Option<(midi_file::MidiFile, PathBuf)>> {
    log::info!("File path = {path:?}");

    let thread = crate::utils::task::thread::spawn("midi-loader".into(), move || {
        let midi = midi_file::MidiFile::new(&path).map_err(anyhow::Error::msg)?;
        Ok(Some((midi, path)))
    });

    thread
        .join()
        .await
        .map_err(|_| anyhow::anyhow!("MIDI loader failed"))?
}
