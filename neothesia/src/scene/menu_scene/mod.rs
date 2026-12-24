mod state;
use bytes::Bytes;
use state::{Page, UiState};

mod midi_picker;
use midi_picker::{is_midi_file, open_midi_file, open_midi_file_picker};

mod neo_btn;
use neo_btn::{neo_btn, neo_btn_icon};

mod settings;
mod touch;
mod tracks;

use std::{collections::HashSet, future::Future, time::Duration};

use crate::utils::{BoxFuture, noop_waker_ref, window::WinitEvent};
use neothesia_core::render::{BgPipeline, ImageIdentifier, QuadRenderer, TextRenderer};

use winit::{
    event::WindowEvent,
    keyboard::{Key, NamedKey},
};

use crate::{NeothesiaEvent, context::Context, icons, locals, scene::Scene, song::Song};
use midi_file::midly::MidiMessage;

use super::{
    NuonRenderer,
    piano_input::{PianoArea, PianoInput},
};

type MsgFn = Box<dyn FnOnce(&mut UiState, &mut Context)>;

struct MenuLayout {
    size: nuon::Size,
    center_x: f32,
    footer: nuon::Rect,
}

fn import_file<T, Fut, FN>(data: &mut UiState, future: Fut, apply: FN) -> BoxFuture<MsgFn>
where
    T: 'static,
    Fut: Future<Output = anyhow::Result<Option<T>>> + Send + 'static,
    FN: FnOnce(T, &mut UiState, &mut Context) + Send + 'static,
{
    data.is_loading = true;
    data.file_error = None;
    Box::pin(async {
        let res = future.await;
        let f: MsgFn = Box::new(move |data, ctx| {
            data.is_loading = false;
            match res {
                Ok(Some(file)) => apply(file, data, ctx),
                Ok(None) => return,
                Err(err) => {
                    log::error!("Could not open file: {err:#}");
                    data.file_error = Some(std::time::Instant::now());
                }
            }
            ctx.finish_import();
        });
        f
    })
}

#[derive(Default, Debug)]
struct MidiInputState {
    input_keys: HashSet<u8>,
}

impl MidiInputState {
    fn note_on(&mut self, note: u8) {
        self.input_keys.insert(note);
    }

    fn note_off(&mut self, note: u8) {
        self.input_keys.remove(&note);
    }

    fn is_pressed(&self, note: u8) -> bool {
        self.input_keys.contains(&note)
    }
}

pub struct MenuScene {
    bg_pipeline: BgPipeline,
    text_renderer: TextRenderer,
    nuon_renderer: NuonRenderer,

    logo: ImageIdentifier,

    state: UiState,

    context: std::task::Context<'static>,
    futures: Vec<BoxFuture<MsgFn>>,

    quad_pipeline: QuadRenderer,
    nuon: nuon::Ui,
    touches: Vec<touch::MenuTouch>,
    preview: Option<PianoArea>,
    piano_input: PianoInput,

    midi_input_state: MidiInputState,
}

impl MenuScene {
    pub fn new(ctx: &mut Context, song: Option<Song>) -> Self {
        let iced_state = UiState::new(ctx, song);

        let quad_pipeline = ctx.quad_renderer_factory.new_renderer();
        let text_renderer = ctx.text_renderer_factory.new_renderer();

        let mut nuon_renderer = NuonRenderer::new(ctx);

        let logo = Bytes::from_static(include_bytes!("../../../../assets/banner.png"));
        let logo = nuon_renderer.add_image(neothesia_core::render::Image::new(
            &ctx.gpu.device,
            &ctx.gpu.queue,
            logo,
        ));

        Self {
            bg_pipeline: BgPipeline::new(&ctx.gpu),
            text_renderer,
            state: iced_state,
            nuon_renderer,

            logo,

            context: std::task::Context::from_waker(noop_waker_ref()),
            futures: Vec::new(),

            quad_pipeline,
            nuon: nuon::Ui::new(),
            touches: Vec::new(),
            preview: None,
            piano_input: PianoInput::default(),
            midi_input_state: MidiInputState::default(),
        }
    }

    fn main_ui(&mut self, ctx: &mut Context) {
        if self.state.is_loading() {
            let width = ctx.window_state.logical_size.width;
            let height = ctx.window_state.logical_size.height;

            nuon::label()
                .size(width, height)
                .font_size(30.0)
                .text(locals::menu::loading())
                .text_justify(nuon::TextAlign::Center)
                .build(&mut self.nuon);
            return;
        }

        let mut nuon = std::mem::replace(&mut self.nuon, nuon::Ui::new());

        let page = *self.state.current();
        let bounds = ctx.window_state.menu_bounds();
        let layout = MenuLayout {
            size: bounds.size,
            center_x: ctx.window_state.logical_size.width / 2.0 - bounds.min_x(),
            footer: ctx
                .window_state
                .footer_bounds(70.0)
                .translate(-bounds.origin.to_vector()),
        };
        nuon::translate()
            .pos(bounds.min_x(), bounds.min_y())
            .build(&mut nuon, |ui| match page {
                Page::Exit => self.exit_page_ui(ctx, ui, bounds.size),
                Page::Main => self.main_page_ui(ctx, ui, layout),
                Page::Settings => self.settings_page_ui(ctx, ui, layout),
                Page::TrackSelection => self.tracks_page_ui(ctx, ui, layout),
            });
        if self.state.current() != &page {
            self.cancel_input(ctx);
            nuon.cancel_input();
        }

        if self
            .state
            .file_error
            .is_some_and(|time| time.elapsed() < Duration::from_secs(4))
        {
            nuon::layer().overlay(true).build(&mut nuon, |ui| {
                let width = 400.0_f32.min(bounds.width());
                let x = bounds.min_x() + nuon::center_x(bounds.width(), width);
                let y = bounds.max_y() - 125.0;
                nuon::quad()
                    .pos(x, y)
                    .size(width, 44.0)
                    .color([74, 68, 88])
                    .border_radius([8.0; 4])
                    .build(ui);
                nuon::label()
                    .pos(x, y)
                    .size(width, 44.0)
                    .text(locals::menu::open_failed())
                    .text_justify(nuon::TextAlign::Center)
                    .build(ui);
            });
        }

        self.nuon = nuon;
    }

    fn exit_page_ui(&mut self, ctx: &mut Context, ui: &mut nuon::Ui, size: nuon::Size) {
        let (win_w, win_h) = size.to_tuple();

        let btn_w = 320.0_f32.min((win_w - 25.0) / 2.0);
        let btn_h = 50.0;
        let btn_gap = 5.0;

        let text_h = 80.0;

        let full_w = btn_w * 2.0 + btn_gap;
        let full_h = btn_h + text_h;

        nuon::translate()
            .x(nuon::center_x(win_w, full_w))
            .y(nuon::center_y(win_h, full_h))
            .build(ui, |ui| {
                nuon::label()
                    .text(locals::menu::exit_question())
                    .font_size(30.0)
                    .size(full_w, text_h)
                    .build(ui);

                nuon::translate().y(text_h).add_to_current(ui);

                if neo_btn()
                    .size(btn_w, btn_h)
                    .label(locals::menu::no())
                    .build(ui)
                {
                    self.state.go_back();
                }

                nuon::translate().x(btn_w).add_to_current(ui);
                nuon::translate().x(btn_gap).add_to_current(ui);

                if neo_btn()
                    .size(btn_w, btn_h)
                    .label(locals::menu::yes())
                    .build(ui)
                {
                    ctx.proxy.send_event(NeothesiaEvent::Exit).ok();
                }
            });
    }

    fn main_page_ui(&mut self, ctx: &mut Context, ui: &mut nuon::Ui, layout: MenuLayout) {
        let (win_w, win_h) = layout.size.to_tuple();

        // Keep the entire button stack above the song and playback controls.
        let available = (win_h - 80.0).max(0.0);
        let scale = (available / 450.0).min(1.0);
        let w = 450.0_f32.min(win_w - 32.0);
        let h = (80.0 * scale).max(48.0);
        let gap = 10.0 * scale;
        let post_logo_gap = 40.0 * scale * scale;
        let buttons_h = 3.0 * h + 2.0 * gap + post_logo_gap;
        let logo_h = (118.0 * scale)
            .min((win_w - 32.0) * 118.0 / 650.0)
            .min(available - buttons_h - 12.0)
            .max(0.0);
        let logo_w = logo_h * 650.0 / 118.0;
        let top = (win_h / 5.0).min((available - buttons_h - logo_h) * 0.55);

        // Keep the logo centered on the screen when the camera changes sides.
        let half = logo_w.max(w) / 2.0;
        let center = layout.center_x.clamp(half, win_w - half);
        nuon::translate().x(center).y(top).build(ui, |ui| {
            nuon::image(self.logo)
                .x(-logo_w / 2.0)
                .size(logo_w, logo_h)
                .build(ui);

            nuon::translate()
                .x(-w / 2.0)
                .y(logo_h + post_logo_gap)
                .build(ui, |ui| {
                    if neo_btn()
                        .size(w, h)
                        .label(locals::menu::select_file())
                        .build(ui)
                    {
                        self.futures
                            .push(open_midi_file_picker(&mut self.state, ctx));
                    }

                    nuon::translate().y(h + gap).add_to_current(ui);

                    if neo_btn()
                        .size(w, h)
                        .label(locals::menu::settings())
                        .build(ui)
                    {
                        self.state.go_to(Page::Settings);
                    }

                    nuon::translate().y(h + gap).add_to_current(ui);

                    if neo_btn().size(w, h).label(locals::menu::exit()).build(ui) {
                        self.state.go_back();
                    }
                });
        });

        let footer = layout.footer;
        nuon::translate()
            .pos(footer.min_x(), footer.min_y())
            .build(ui, |ui| {
                let gap = 10.0;
                let btn_w = 80.0;
                let btn_h = 60.0;

                if let Some(song) = self.state.song() {
                    nuon::label()
                        .text(&song.file.name)
                        .size(footer.width(), 60.0)
                        .font_size(16.0)
                        .build(ui);
                }

                nuon::translate().build(ui, |ui| {
                    nuon::translate().x(gap).add_to_current(ui);

                    if neo_btn()
                        .size(btn_w, btn_h)
                        .icon(icons::balloon_icon())
                        .color([100; 3])
                        .tooltip(locals::menu::freeplay())
                        .build(ui)
                    {
                        state::freeplay(&self.state, ctx);
                    }
                });

                if self.state.song().is_none() {
                    return;
                }

                nuon::translate().x(footer.width()).build(ui, |ui| {
                    nuon::translate().x(-btn_w - gap).add_to_current(ui);

                    if neo_btn()
                        .size(btn_w, btn_h)
                        .icon(icons::play_icon())
                        .tooltip(locals::menu::play())
                        .build(ui)
                    {
                        state::play(&self.state, ctx);
                    }

                    nuon::translate().x(-btn_w - gap).add_to_current(ui);

                    if neo_btn()
                        .size(btn_w, btn_h)
                        .icon(icons::note_list_icon())
                        .tooltip(locals::menu::tracks())
                        .build(ui)
                    {
                        self.state.go_to(Page::TrackSelection);
                    }
                });
            });
    }
}

impl Scene for MenuScene {
    fn go_back(&mut self, ctx: &mut Context) -> bool {
        if self.nuon.dismiss_popup() {
            return true;
        }
        if self.state.current() == &Page::Main {
            return false;
        }
        self.cancel_input(ctx);
        self.state.go_back();
        true
    }

    #[profiling::function]
    fn update(&mut self, ctx: &mut Context, delta: Duration) {
        self.quad_pipeline.clear();
        self.bg_pipeline.update_time(delta);
        self.state.tick(ctx);

        self.futures
            .retain_mut(|f| match f.as_mut().poll(&mut self.context) {
                std::task::Poll::Ready(msg) => {
                    msg(&mut self.state, ctx);
                    false
                }
                std::task::Poll::Pending => true,
            });

        self.state.tick(ctx);

        self.main_ui(ctx);

        super::render_nuon(&mut self.nuon, &mut self.nuon_renderer, ctx);

        self.text_renderer.update(
            ctx.window_state.physical_size,
            ctx.window_state.scale_factor as f32,
        );
        self.quad_pipeline.prepare();
    }

    #[profiling::function]
    fn render<'pass>(&'pass mut self, rpass: &mut wgpu_jumpstart::RenderPass<'pass>) {
        self.bg_pipeline.render(rpass);
        self.quad_pipeline.render(rpass);
        self.text_renderer.render(rpass);
        self.nuon_renderer.render(rpass);
    }

    fn window_event(&mut self, ctx: &mut Context, event: &WindowEvent) {
        if matches!(event, WindowEvent::Focused(false)) {
            self.cancel_input(ctx);
        }
        if let Some(area) = &self.preview
            && self
                .piano_input
                .handle_area(area, &ctx.window_state, event, |message| {
                    ctx.output_manager
                        .connection()
                        .midi_event(0.into(), message);
                })
        {
            return;
        }
        if let WindowEvent::Touch(touch) = event
            && matches!(self.state.current(), Page::Settings | Page::TrackSelection)
        {
            self.handle_touch(&ctx.window_state, touch);
            return;
        }

        if let WindowEvent::MouseWheel { delta, .. } = event {
            let y = match delta {
                winit::event::MouseScrollDelta::LineDelta(_, y) => y * 60.0,
                winit::event::MouseScrollDelta::PixelDelta(position) => position.y as f32,
            };

            self.nuon.mouse_wheel(y);
        }

        if let WindowEvent::DroppedFile(path) = event {
            if !matches!(self.state.current(), Page::Main) {
                log::warn!("Ignoring dropped file {path:?}, not on the main menu");
            } else if self.state.is_loading() {
                log::warn!("Ignoring dropped file {path:?}, another file is still loading");
            } else if is_midi_file(path) {
                self.futures
                    .push(open_midi_file(&mut self.state, path.clone()));
            } else {
                log::warn!("Ignoring dropped file {path:?}, not a MIDI file");
            }
        }

        super::handle_nuon_window_event(&mut self.nuon, event, ctx);
        if event.back_mouse_pressed() || event.key_pressed(Key::Named(NamedKey::Escape)) {
            if !self.go_back(ctx) {
                self.state.go_to(Page::Exit);
            }
            return;
        }

        match self.state.current() {
            Page::Exit => {
                if event.key_pressed(Key::Named(NamedKey::Enter)) {
                    ctx.proxy.send_event(NeothesiaEvent::Exit).unwrap();
                }
            }
            Page::Main => {
                if !self.state.is_loading() && event.key_pressed(Key::Named(NamedKey::Tab)) {
                    self.futures
                        .push(open_midi_file_picker(&mut self.state, ctx));
                }

                if event.key_pressed(Key::Named(NamedKey::Enter)) {
                    state::play(&self.state, ctx)
                }

                if event.key_pressed(Key::Character("s")) {
                    self.state.go_to(Page::Settings);
                }

                if event.key_pressed(Key::Character("t")) {
                    self.state.go_to(Page::TrackSelection);
                }

                if event.key_pressed(Key::Character("f")) {
                    state::freeplay(&self.state, ctx);
                }
            }
            Page::Settings => {}
            Page::TrackSelection => {
                if event.key_pressed(Key::Named(NamedKey::Enter)) {
                    state::play(&self.state, ctx);
                }
            }
        }
    }

    fn midi_event(&mut self, ctx: &mut Context, channel: u8, message: &MidiMessage) {
        match message {
            MidiMessage::NoteOn { key, .. } => {
                self.midi_input_state.note_on(key.as_int());
                self.handle_range_detection_noteon(ctx, key.as_int());
            }
            MidiMessage::NoteOff { key, .. } => {
                self.midi_input_state.note_off(key.as_int());
            }
            _ => {}
        }
        ctx.output_manager
            .connection()
            .midi_event(channel.into(), *message);
    }
}
