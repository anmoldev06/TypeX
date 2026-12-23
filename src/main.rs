#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;
mod ui;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use eframe::egui::{self, ColorImage, Rounding, Stroke, TextureHandle, TextureOptions, Vec2};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon as TrayIconImage, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use typex::engine::{DictationEngine, EngineEvent};
use typex::win_capsule::WinCapsuleHandle;

use ui::dictionary_view::DictionaryViewState;
use ui::history_view::HistoryViewState;
use ui::rules_view::RulesViewState;
use ui::settings_view::SettingsViewState;
use ui::text_view::TextViewState;
use ui::NavTab;

const LOGO_BYTES: &[u8] = include_bytes!("../public/logo.png");

fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(LOGO_BYTES)
        .ok()?
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn load_tray_icon_image() -> Option<TrayIconImage> {
    let img = image::load_from_memory(LOGO_BYTES)
        .ok()?
        .resize_exact(32, 32, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let (width, height) = img.dimensions();
    TrayIconImage::from_rgba(img.into_raw(), width, height).ok()
}

fn load_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(LOGO_BYTES).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    let color_img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture("typex_logo", color_img, TextureOptions::LINEAR))
}

struct TrayState {
    _tray: TrayIcon,
    open_id: MenuId,
    quit_id: MenuId,
}

fn setup_tray() -> Option<TrayState> {
    let icon = load_tray_icon_image()?;
    let menu = Menu::new();
    let open_item = MenuItem::new("Open TypeX", true, None);
    let quit_item = MenuItem::new("Quit", true, None);
    let open_id = open_item.id().clone();
    let quit_id = quit_item.id().clone();

    let _ = menu.append_items(&[&open_item, &PredefinedMenuItem::separator(), &quit_item]);

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("TypeX — Voice Dictation")
        .with_icon(icon)
        .build()
        .ok()?;

    Some(TrayState {
        _tray: tray,
        open_id,
        quit_id,
    })
}

struct TypeXApp {
    engine: Arc<DictationEngine>,
    _capsule: WinCapsuleHandle,
    active_tab: NavTab,
    logo_tex: Option<TextureHandle>,
    text_view: TextViewState,
    history_view: HistoryViewState,
    dictionary_view: DictionaryViewState,
    rules_view: RulesViewState,
    settings_view: SettingsViewState,
    hotkey_manager: Option<GlobalHotKeyManager>,
    registered_hotkey: Option<HotKey>,
    registered_hotkey_id: Arc<AtomicU32>,
    _tray: Option<TrayState>,
    hidden_to_tray: Arc<AtomicBool>,
    cached_state: typex::store::AppStatePayload,
    icon_applied: bool,
    quitting: bool,
}

impl TypeXApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);

        let engine = Arc::new(DictationEngine::new().expect("Failed to initialize DictationEngine"));
        let capsule = WinCapsuleHandle::spawn(Arc::clone(&engine));
        engine.set_capsule(capsule.clone());
        let repaint_ctx = cc.egui_ctx.clone();
        engine.set_repaint_callback(move || repaint_ctx.request_repaint());

        let state = engine.get_state();

        let hotkey_manager = GlobalHotKeyManager::new().ok();
        let mut registered_hotkey = None;
        let registered_hotkey_id = Arc::new(AtomicU32::new(0));
        if let Some(mgr) = &hotkey_manager {
            if let Ok(hk) = DictationEngine::parse_hotkey(&state.settings.hotkey) {
                if mgr.register(hk).is_ok() {
                    registered_hotkey_id.store(hk.id(), Ordering::Relaxed);
                    registered_hotkey = Some(hk);
                }
            }
        }

        let hk_engine = Arc::clone(&engine);
        let hk_id_ref = Arc::clone(&registered_hotkey_id);
        let hk_ctx = cc.egui_ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            let active_id = hk_id_ref.load(Ordering::Relaxed);
            if active_id != 0 && event.id() == active_id {
                let mode = hk_engine.get_state().settings.hotkey_mode;
                if mode == "push_to_talk" {
                    match event.state {
                        HotKeyState::Pressed => {
                            if !hk_engine.is_listening() {
                                let _ = hk_engine.start_dictation();
                            }
                        }
                        HotKeyState::Released => {
                            if hk_engine.is_listening() {
                                hk_engine.stop_dictation();
                            }
                        }
                    }
                } else if event.state == HotKeyState::Pressed {
                    hk_engine.toggle_dictation();
                }
                hk_ctx.request_repaint();
            }
        }));

        let hidden_to_tray = Arc::new(AtomicBool::new(
            std::env::args().any(|a| a == "--minimized"),
        ));
        let tray = setup_tray();
        if let Some(t) = &tray {
            let open_id = t.open_id.clone();
            let quit_id = t.quit_id.clone();
            let menu_engine = Arc::clone(&engine);
            let menu_ctx = cc.egui_ctx.clone();
            let menu_hidden = Arc::clone(&hidden_to_tray);
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                if event.id == open_id {
                    menu_hidden.store(false, Ordering::Relaxed);
                    typex::paste::restore_window_by_title("TypeX");
                    menu_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    menu_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    menu_ctx.request_repaint();
                } else if event.id == quit_id {
                    menu_engine.cancel_dictation();
                    std::process::exit(0);
                }
            }));

            let tray_ctx = cc.egui_ctx.clone();
            let tray_hidden = Arc::clone(&hidden_to_tray);
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if matches!(
                    ev,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    }
                ) {
                    tray_hidden.store(false, Ordering::Relaxed);
                    typex::paste::restore_window_by_title("TypeX");
                    tray_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    tray_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    tray_ctx.request_repaint();
                }
            }));
        }

        let logo_tex = load_logo_texture(&cc.egui_ctx);

        Self {
            engine,
            _capsule: capsule,
            active_tab: NavTab::TextView,
            logo_tex,
            text_view: TextViewState::default(),
            history_view: HistoryViewState::default(),
            dictionary_view: DictionaryViewState::default(),
            rules_view: RulesViewState::default(),
            settings_view: SettingsViewState::default(),
            hotkey_manager,
            registered_hotkey,
            registered_hotkey_id,
            _tray: tray,
            hidden_to_tray,
            cached_state: state,
            icon_applied: false,
            quitting: false,
        }
    }

    fn update_global_hotkey(&mut self, spec: &str) {
        let Some(mgr) = &self.hotkey_manager else {
            return;
        };
        if let Some(old) = self.registered_hotkey.take() {
            let _ = mgr.unregister(old);
        }
        self.registered_hotkey_id.store(0, Ordering::Relaxed);
        if let Ok(new_hk) = DictationEngine::parse_hotkey(spec) {
            if mgr.register(new_hk).is_ok() {
                self.registered_hotkey_id.store(new_hk.id(), Ordering::Relaxed);
                self.registered_hotkey = Some(new_hk);
            }
        }
    }

    fn poll_engine_events(&mut self) -> bool {
        let mut dirty = false;
        while let Some(ev) = self.engine.try_recv_event() {
            match ev {
                EngineEvent::Level(_) => {}
                EngineEvent::CapsuleState { phase, message, .. } => {
                    if phase == typex::engine::CapsulePhase::Error {
                        if let Some(msg) = message {
                            self.text_view.status_msg = Some((msg, true));
                        }
                    }
                    dirty = true;
                }
                EngineEvent::HistoryAdded(entry) => {
                    self.text_view.scratchpad = entry.cleaned_text;
                    self.text_view.last_target_app = entry.target_app;
                    self.text_view.status_msg = None;
                    dirty = true;
                }
                EngineEvent::RerunCleanup(res) => {
                    self.text_view.is_rerunning = false;
                    match res {
                        Ok(cleaned) => {
                            self.text_view.scratchpad = cleaned;
                            self.text_view.status_msg =
                                Some(("AI cleanup complete".into(), false));
                        }
                        Err(e) => {
                            self.text_view.status_msg = Some((e, true));
                        }
                    }
                }
                EngineEvent::TestConnection(res) => {
                    self.settings_view.testing_connection = false;
                    match res {
                        Ok(models) => {
                            let count = models.len();
                            self.settings_view.live_models = models;
                            self.settings_view.status_msg =
                                Some((format!("Connected! Loaded {count} models."), false));
                        }
                        Err(e) => {
                            self.settings_view.status_msg = Some((e, true));
                        }
                    }
                }
            }
        }
        dirty
    }
}

impl eframe::App for TypeXApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.icon_applied {
            typex::paste::apply_exe_icon_to_window("TypeX");
            self.icon_applied = true;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            self.hidden_to_tray.store(true, Ordering::Relaxed);
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            typex::sys_win::trim_working_set();
            return;
        }

        let events_dirty = self.poll_engine_events();

        if self.hidden_to_tray.load(Ordering::Relaxed) {
            if events_dirty {
                self.cached_state = self.engine.get_state();
                typex::sys_win::trim_working_set();
            }
            return;
        }

        let had_input = ctx.input(|i| i.pointer.any_released() || !i.events.is_empty());
        if events_dirty || had_input {
            self.cached_state = self.engine.get_state();
        }
        let state = &self.cached_state;
        let is_listening = self.engine.is_listening();

        egui::SidePanel::left("typex_sidebar")
            .exact_width(220.0)
            .resizable(false)
            .show_separator_line(true)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SOFT)
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(28.0))
                                .rounding(Rounding::same(6.0)),
                        );
                    }
                    ui.label(
                        egui::RichText::new("TypeX")
                            .color(theme::INK)
                            .size(18.0)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::pill_badge(
                            ui,
                            "v0.1",
                            theme::BG_CARD,
                            theme::MUTED,
                            theme::HAIRLINE,
                        );
                    });
                });

                ui.add_space(20.0);

                for tab in NavTab::ALL {
                    let selected = self.active_tab == tab;
                    let (bg, fg, border) = if selected {
                        (theme::BG_CARD, theme::INK, theme::HAIRLINE_STRONG)
                    } else {
                        (egui::Color32::TRANSPARENT, theme::MUTED, egui::Color32::TRANSPARENT)
                    };
                    let row_w = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 36.0), egui::Sense::click());
                    let hovered = resp.hovered();
                    let fill = if selected {
                        bg
                    } else if hovered {
                        theme::BG_CARD
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let stroke = if selected {
                        Stroke::new(1.0_f32, border)
                    } else {
                        Stroke::NONE
                    };
                    ui.painter()
                        .rect(rect, Rounding::same(theme::RADIUS_CONTROL), fill, stroke);
                    if selected {
                        let bar = egui::Rect::from_min_size(
                            egui::pos2(rect.left() + 2.0, rect.top() + 8.0),
                            Vec2::new(3.0, rect.height() - 16.0),
                        );
                        ui.painter()
                            .rect_filled(bar, Rounding::same(2.0), theme::PRIMARY);
                    }
                    let text_color = if selected {
                        theme::INK
                    } else if hovered {
                        theme::BODY
                    } else {
                        fg
                    };
                    ui.painter().text(
                        egui::pos2(rect.left() + 14.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        tab.label(),
                        egui::FontId::proportional(13.5),
                        text_color,
                    );
                    if resp.clicked() {
                        self.active_tab = tab;
                    }
                    ui.add_space(2.0);
                }

                let spacer = (ui.available_height() - 146.0).max(16.0);
                ui.add_space(spacer);

                egui::Frame::none()
                    .fill(theme::BG_CARD)
                    .stroke(Stroke::new(1.0_f32, theme::HAIRLINE))
                    .rounding(Rounding::same(theme::RADIUS_CONTROL))
                    .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new("ACTIVE HOTKEY")
                                .color(theme::MUTED)
                                .size(10.5),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&state.settings.hotkey)
                                    .color(theme::PRIMARY)
                                    .size(13.0)
                                    .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let mode_label =
                                        if state.settings.hotkey_mode == "push_to_talk" {
                                            "PTT"
                                        } else {
                                            "Toggle"
                                        };
                                    ui.label(
                                        egui::RichText::new(mode_label)
                                            .color(theme::MUTED)
                                            .size(11.0),
                                    );
                                },
                            );
                        });
                    });

                ui.add_space(10.0);

                let dictate_btn = if is_listening {
                    egui::Button::new(
                        egui::RichText::new("Stop")
                            .color(theme::INK)
                            .size(14.0)
                            .strong(),
                    )
                    .fill(theme::ROSE)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(theme::RADIUS_CONTROL))
                    .min_size(Vec2::new(ui.available_width(), 38.0))
                } else {
                    egui::Button::new(
                        egui::RichText::new("Dictate")
                            .color(theme::ON_PRIMARY)
                            .size(14.0)
                            .strong(),
                    )
                    .fill(theme::PRIMARY)
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(theme::RADIUS_CONTROL))
                    .min_size(Vec2::new(ui.available_width(), 38.0))
                };

                let btn_clicked = ui
                    .vertical_centered(|ui| ui.add(dictate_btn).clicked())
                    .inner;
                if btn_clicked {
                    if is_listening {
                        self.engine.stop_dictation();
                    } else if let Err(e) = self.engine.start_dictation() {
                        self.text_view.status_msg = Some((e, true));
                    }
                }
            });

        let mut hotkey_to_update: Option<String> = None;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(egui::Margin::same(24.0)),
            )
            .show(ctx, |ui| match self.active_tab {
                NavTab::TextView => {
                    self.text_view
                        .show(ui, &self.engine, &state.history, is_listening);
                }
                NavTab::History => {
                    self.history_view.show(ui, &self.engine, &state.history);
                }
                NavTab::Dictionary => {
                    self.dictionary_view.show(
                        ui,
                        &self.engine,
                        &state.dictionary,
                        &state.snippets,
                    );
                }
                NavTab::Rules => {
                    self.rules_view.show(
                        ui,
                        &self.engine,
                        &state.global_rules,
                        &state.app_rules,
                        &state.settings,
                    );
                }
                NavTab::Settings => {
                    let act = self.settings_view.show(ui, &self.engine, &state.settings);
                    if let Some(new_hk) = act.hotkey_updated {
                        hotkey_to_update = Some(new_hk);
                    }
                }
            });
        if let Some(new_hk) = hotkey_to_update {
            self.update_global_hotkey(&new_hk);
        }
    }
}

fn main() -> eframe::Result<()> {
    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let Some(_instance_guard) = typex::sys_win::acquire_single_instance_or_focus(!start_minimized)
    else {
        return Ok(());
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1120.0, 740.0])
        .with_min_inner_size([880.0, 600.0])
        .with_visible(!start_minimized);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "TypeX",
        options,
        Box::new(|cc| Ok(Box::new(TypeXApp::new(cc)))),
    )
}
