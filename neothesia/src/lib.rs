#![allow(clippy::collapsible_match, clippy::single_match)]

mod context;
mod icons;
mod input_manager;
mod locals;
mod output_manager;
mod platform;
mod scene;
mod song;
mod utils;

use std::{sync::Arc, time::Duration};

use context::Context;
use scene::{Scene, menu_scene, playing_scene};
use song::Song;
use utils::window::WindowState;

use midi_file::midly::MidiMessage;
use neothesia_core::{config, render};
use wgpu_jumpstart::{Gpu, Surface, TransformUniform};
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, TouchPhase, WindowEvent},
    event_loop::{EventLoop, EventLoopProxy},
    keyboard::NamedKey,
};

use crate::utils::window::WinitEvent;

#[derive(Debug)]
pub enum NeothesiaEvent {
    /// Go to playing scene
    Play(song::Song),
    FreePlay(Option<song::Song>),
    /// Go to main menu scene
    MainMenu(Option<song::Song>),
    #[cfg(target_os = "android")]
    Back,
    #[cfg(target_os = "android")]
    Interrupted,
    MidiInput {
        /// The MIDI channel that this message is associated with.
        channel: u8,
        /// The MIDI message type and associated data.
        message: MidiMessage,
    },
    Exit,
}

struct Neothesia {
    context: Context,
    game_scene: Box<dyn Scene>,
    // We are dropping surface last, because of some wgpu internal ref-counting errors that cause libwayland crasch
    surface: Option<Surface>,
    is_occluded: bool,
    #[cfg(target_os = "android")]
    android: platform::AndroidState,
}

impl Neothesia {
    fn new(mut context: Context, surface: Surface) -> Self {
        let song = Song::from_env(&context);
        let game_scene = menu_scene::MenuScene::new(&mut context, song);

        context.resize();
        context.gpu.submit();

        Self {
            context,
            surface: Some(surface),
            game_scene: Box::new(game_scene),
            is_occluded: false,
            #[cfg(target_os = "android")]
            android: Default::default(),
        }
    }

    #[cfg(target_os = "android")]
    fn interrupt(&mut self) {
        self.context.window_state.left_mouse_btn = false;
        self.game_scene.interrupt(&self.context);
        self.context.output_manager.connection().stop_all();
        self.android.set_audio_focus(&self.context, false);
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: &WindowEvent,
    ) {
        self.context.window_state.window_event(event);

        match event {
            #[cfg(target_os = "android")]
            WindowEvent::Focused(false) => self.interrupt(),
            // Windows sets size to 0 on minimise
            WindowEvent::Resized(ps) if ps.width > 0 && ps.height > 0 => {
                if let Some(surface) = &mut self.surface {
                    surface.resize_swap_chain(ps.width, ps.height);
                }

                self.context.resize();
                self.context.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.context.resize();
            }
            WindowEvent::KeyboardInput { .. } => {
                use winit::keyboard::Key;

                // Android 13+ can deliver both the key and the system Back callback.
                #[cfg(target_os = "android")]
                if event.key_released(Key::Named(NamedKey::BrowserBack))
                    && winit::platform::android::activity::AndroidApp::sdk_version() < 33
                {
                    self.user_event(event_loop, NeothesiaEvent::Back);
                    return;
                }

                let modifiers = self.context.window_state.modifiers_state;

                if event.key_released(Key::Named(NamedKey::F11))
                    || (event.key_pressed(Key::Character("f")) && modifiers.control_key())
                {
                    if self.context.window.fullscreen().is_some() {
                        self.context.window.set_fullscreen(None);
                    } else {
                        let monitor = self.context.window.current_monitor();
                        if let Some(monitor) = monitor {
                            let f = winit::window::Fullscreen::Borderless(Some(monitor));
                            self.context.window.set_fullscreen(Some(f));
                        } else {
                            let f = winit::window::Fullscreen::Borderless(None);
                            self.context.window.set_fullscreen(Some(f));
                        }
                    }
                    return;
                }
            }
            WindowEvent::RedrawRequested => {
                if self.is_occluded || self.surface.is_none() {
                    return;
                }

                let delta = self.context.frame_timestamp.elapsed();
                self.context.frame_timestamp = std::time::Instant::now();

                self.update(delta);
                self.render();
                profiling::finish_frame!();
            }
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Occluded(is_occluded) => {
                self.is_occluded = *is_occluded;
            }
            _ => {}
        }

        if !event.redraw_requested() {
            self.game_scene.window_event(&mut self.context, event);
        }
    }

    fn user_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        event: NeothesiaEvent,
    ) {
        match event {
            #[cfg(target_os = "android")]
            NeothesiaEvent::Interrupted => self.interrupt(),
            #[cfg(target_os = "android")]
            NeothesiaEvent::Back => {
                if !self.game_scene.go_back(&mut self.context)
                    && let Err(err) = platform::move_to_background(event_loop)
                {
                    log::error!("Could not background the app: {err}");
                }
            }
            NeothesiaEvent::Play(song) => {
                let to = playing_scene::PlayingScene::new(&mut self.context, song);
                self.game_scene = Box::new(to);
            }
            NeothesiaEvent::FreePlay(song) => {
                let to = scene::freeplay::FreeplayScene::new(&mut self.context, song);
                self.game_scene = Box::new(to);
            }
            NeothesiaEvent::MainMenu(song) => {
                let to = menu_scene::MenuScene::new(&mut self.context, song);
                self.game_scene = Box::new(to);
            }
            NeothesiaEvent::MidiInput { channel, message } => {
                #[cfg(target_os = "android")]
                if self.surface.is_none() || !self.context.window_state.focused {
                    return;
                }
                // Apply user velocity range
                let message = match message {
                    MidiMessage::NoteOn { key, vel } => MidiMessage::NoteOn {
                        key,
                        vel: self.context.config.map_input_velocity(vel.as_int()).into(),
                    },
                    message => message,
                };

                self.game_scene
                    .midi_event(&mut self.context, channel, &message);
            }
            NeothesiaEvent::Exit => {
                event_loop.exit();
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &winit::event_loop::ActiveEventLoop) {
        if self.surface.is_some() {
            self.context.window.request_redraw();
        }
    }

    #[profiling::function]
    fn update(&mut self, delta: Duration) {
        #[cfg(debug_assertions)]
        self.context.fps_ticker.tick();

        self.game_scene.update(&mut self.context, delta);
        #[cfg(target_os = "android")]
        {
            self.android.check_incoming(&mut self.context);
            self.android.set_audio_focus(
                &self.context,
                self.context.window_state.focused && self.game_scene.needs_audio_focus(),
            );
        }
    }

    fn recreate_surface(&mut self) {
        let size = self.context.window.inner_size();
        let surface = self
            .context
            .gpu
            .recreate_surface(self.context.window.clone().into(), size.width, size.height)
            .unwrap();
        self.surface = Some(surface);
    }

    #[profiling::function]
    fn render(&mut self) {
        let Some(surface) = &mut self.surface else {
            return;
        };
        let frame = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                return;
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                drop(texture);
                surface.configure();
                return;
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                surface.configure();
                return;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.recreate_surface();
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => unreachable!(),
        };

        let view = &frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        {
            let bg_color = self.context.config.background_color();
            let bg_color = wgpu_jumpstart::Color::from(bg_color).into_linear_wgpu_color();
            let rpass = self
                .context
                .gpu
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Main Neothesia Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(bg_color),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],

                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

            let mut rpass = wgpu_jumpstart::RenderPass::new(rpass, frame.texture.size());

            self.game_scene.render(&mut rpass);
        }

        self.context.gpu.submit();

        self.context.window.pre_present_notify();
        self.context.gpu.queue.present(frame);
        self.context.text_renderer_factory.end_frame();
    }
}

// This is so stupid, but winit holds us at gunpoint with create_window deprecation
struct NeothesiaBootstrap(Option<Neothesia>, EventLoopProxy<NeothesiaEvent>);

impl ApplicationHandler<NeothesiaEvent> for NeothesiaBootstrap {
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Some(app) = &mut self.0 {
            if app.surface.is_none() {
                app.recreate_surface();
                let window = &app.context.window;
                let id = window.id();
                let size = window.inner_size();
                app.context.frame_timestamp = std::time::Instant::now();
                app.window_event(event_loop, id, &WindowEvent::Resized(size));
            }
            return;
        }

        let attributes = winit::window::Window::default_attributes();
        #[cfg(not(target_os = "android"))]
        let attributes = attributes
            .with_inner_size(winit::dpi::LogicalSize {
                width: 1080.0,
                height: 720.0,
            })
            .with_title("Neothesia")
            .with_min_inner_size(winit::dpi::LogicalSize {
                width: 670.0,
                height: 620.0,
            })
            .with_theme(Some(winit::window::Theme::Dark));

        #[cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))]
        let attributes = {
            let mut attributes = attributes;
            use winit::platform::{
                startup_notify::{
                    self, EventLoopExtStartupNotify, WindowAttributesExtStartupNotify,
                },
                wayland::WindowAttributesExtWayland,
            };

            if let Some(token) = event_loop.read_token_from_env() {
                startup_notify::reset_activation_token_env();
                attributes = attributes.with_activation_token(token);
            }

            attributes.with_name("com.github.polymeilex.neothesia", "main")
        };

        let window = event_loop.create_window(attributes).unwrap();

        #[cfg(not(target_os = "android"))]
        if let Err(err) = set_window_icon(&window) {
            log::error!("Failed to load window icon: {err}");
        }

        let window_state = WindowState::new(&window);
        let size = window.inner_size();
        let window = Arc::new(window);
        let (gpu, surface) = pollster::block_on(Gpu::for_window(
            || window.clone().into(),
            || Box::new(event_loop.owned_display_handle()),
            size.width,
            size.height,
        ))
        .unwrap();

        let documents = platform::Documents::new(event_loop);
        let ctx = Context::new(window, window_state, self.1.clone(), gpu, documents);

        let app = Neothesia::new(ctx, surface);
        self.0 = Some(app);
    }

    #[cfg(target_os = "android")]
    fn suspended(&mut self, _: &winit::event_loop::ActiveEventLoop) {
        // Android invalidates the native window before the next resume.
        if let Some(app) = &mut self.0 {
            app.surface = None;
            app.interrupt();
            app.context.config.save();
        }
    }

    fn user_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        event: NeothesiaEvent,
    ) {
        if let Some(app) = self.0.as_mut() {
            app.user_event(event_loop, event);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(app) = self.0.as_mut() else {
            return;
        };

        if let WindowEvent::Touch(touch) = &event {
            if app.game_scene.touch_event(&app.context, touch) {
                return;
            }

            let mut on_event = |event: WindowEvent| {
                app.window_event(event_loop, window_id, &event);
            };

            match touch.phase {
                TouchPhase::Started => {
                    // Touch might happen anywhere on the screen, so send moved event
                    on_event(WindowEvent::CursorMoved {
                        device_id: touch.device_id,
                        position: touch.location,
                    });
                    on_event(WindowEvent::MouseInput {
                        device_id: touch.device_id,
                        state: ElementState::Pressed,
                        button: MouseButton::Left,
                    });
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    on_event(WindowEvent::MouseInput {
                        device_id: touch.device_id,
                        state: ElementState::Released,
                        button: MouseButton::Left,
                    });
                }
                TouchPhase::Moved => {
                    on_event(WindowEvent::CursorMoved {
                        device_id: touch.device_id,
                        position: touch.location,
                    });
                }
            }
        } else {
            app.window_event(event_loop, window_id, &event)
        }
    }

    fn about_to_wait(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if let Some(app) = self.0.as_mut() {
            app.about_to_wait(event_loop)
        }
    }
}

#[cfg(not(target_os = "android"))]
pub fn run() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info, wgpu_hal=error, oxisynth=error"),
    )
    .init();

    #[cfg(feature = "profiling-on")]
    puffin::set_scopes_on(true); // tell puffin to collect data
    #[cfg(feature = "profiling-on")]
    let _server = puffin_http::Server::new("127.0.0.1:8585").ok();

    run_app(EventLoop::with_user_event().build().unwrap());
}

fn run_app(event_loop: EventLoop<NeothesiaEvent>) {
    let proxy = event_loop.create_proxy();

    event_loop
        .run_app(&mut NeothesiaBootstrap(None, proxy))
        .unwrap();
}

#[cfg(not(target_os = "android"))]
fn set_window_icon(window: &winit::window::Window) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Cursor;

    let (icon, w, h) = neothesia_image::load_png(Cursor::new(include_bytes!(
        "../../flatpak/com.github.polymeilex.neothesia.png"
    )))?;

    window.set_window_icon(Some(winit::window::Icon::from_rgba(icon, w, h)?));

    Ok(())
}
