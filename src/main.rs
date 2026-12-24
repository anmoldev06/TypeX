#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod theme;
mod ui;

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use eframe::egui::{self, ColorImage, Rounding, Stroke, TextureHandle, TextureOptions, Vec2};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{
    Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetWindowLongPtrW, TranslateMessage, CREATESTRUCTW,
    GWLP_USERDATA, MSG, WM_CREATE, WM_NCDESTROY, WNDCLASSW,
};

use typex::engine::{DictationEngine, EngineEvent};
use typex::sys_win::{
    self, WM_APP_QUIT_FOR_UPDATE, WM_APP_RELOAD_STATE, WM_APP_SHOW_UI, WM_APP_START_DICTATION,
    WM_APP_STOP_DICTATION,
};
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

fn spawn_or_focus_ui() {
    let title: Vec<u16> = "TypeX\0".encode_utf16().collect();
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
            if !hwnd.0.is_null() {
                typex::paste::restore_window_by_title("TypeX");
                return;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--ui").spawn();
    }
}

fn notify_ui_window_reload() {
    let title: Vec<u16> = "TypeX\0".encode_utf16().collect();
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
            if !hwnd.0.is_null() {
                let _ = PostMessageW(hwnd, WM_APP_RELOAD_STATE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

struct HotkeyIds {
    dictate: AtomicU32,
    fix_hinglish: AtomicU32,
    fix_hindi: AtomicU32,
    fix_english: AtomicU32,
}

impl HotkeyIds {
    fn new() -> Self {
        Self {
            dictate: AtomicU32::new(0),
            fix_hinglish: AtomicU32::new(0),
            fix_hindi: AtomicU32::new(0),
            fix_english: AtomicU32::new(0),
        }
    }

    fn clear(&self) {
        self.dictate.store(0, Ordering::Relaxed);
        self.fix_hinglish.store(0, Ordering::Relaxed);
        self.fix_hindi.store(0, Ordering::Relaxed);
        self.fix_english.store(0, Ordering::Relaxed);
    }
}

fn register_slot(
    mgr: &GlobalHotKeyManager,
    spec: &str,
    id_slot: &AtomicU32,
) -> Option<HotKey> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        id_slot.store(0, Ordering::Relaxed);
        return None;
    }
    let hk = DictationEngine::parse_hotkey(trimmed).ok()?;
    if mgr.register(hk).is_ok() {
        id_slot.store(hk.id(), Ordering::Relaxed);
        Some(hk)
    } else {
        id_slot.store(0, Ordering::Relaxed);
        None
    }
}

fn register_all_hotkeys(
    mgr: &GlobalHotKeyManager,
    settings: &typex::store::Settings,
    registered: &mut Vec<HotKey>,
    ids: &HotkeyIds,
) {
    for old in registered.drain(..) {
        let _ = mgr.unregister(old);
    }
    ids.clear();

    if let Some(hk) = register_slot(mgr, &settings.hotkey, &ids.dictate) {
        registered.push(hk);
    }
    if settings.text_fix_enabled {
        if let Some(hk) = register_slot(mgr, &settings.fix_hotkey_hinglish, &ids.fix_hinglish) {
            registered.push(hk);
        }
        if let Some(hk) = register_slot(mgr, &settings.fix_hotkey_hindi, &ids.fix_hindi) {
            registered.push(hk);
        }
        if let Some(hk) = register_slot(mgr, &settings.fix_hotkey_english, &ids.fix_english) {
            registered.push(hk);
        }
    }
}

struct TrayHostCtx {
    engine: Arc<DictationEngine>,
    hotkey_manager: Option<GlobalHotKeyManager>,
    registered_hotkeys: std::sync::Mutex<Vec<HotKey>>,
    hotkey_ids: Arc<HotkeyIds>,
}

unsafe extern "system" fn tray_host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            // SAFETY: lparam points to CREATESTRUCTW supplied by CreateWindowExW;
            // lpCreateParams is the leaked Box<TrayHostCtx> freed in WM_NCDESTROY.
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            LRESULT(0)
        }
        WM_APP_SHOW_UI => {
            spawn_or_focus_ui();
            LRESULT(0)
        }
        WM_APP_RELOAD_STATE => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const TrayHostCtx;
            if !ptr.is_null() {
                let host = &*ptr;
                let settings = host.engine.reload_from_disk();
                if let Some(mgr) = &host.hotkey_manager {
                    if let Ok(mut list) = host.registered_hotkeys.lock() {
                        register_all_hotkeys(mgr, &settings, &mut list, &host.hotkey_ids);
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_START_DICTATION => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const TrayHostCtx;
            if !ptr.is_null() {
                let host = &*ptr;
                let _ = host.engine.start_dictation();
            }
            LRESULT(0)
        }
        WM_APP_STOP_DICTATION => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const TrayHostCtx;
            if !ptr.is_null() {
                let host = &*ptr;
                host.engine.stop_dictation();
            }
            LRESULT(0)
        }
        WM_APP_QUIT_FOR_UPDATE => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const TrayHostCtx;
            if !ptr.is_null() {
                // SAFETY: ptr is owned by this window until WM_NCDESTROY.
                let host = &*ptr;
                host.engine.cancel_dictation();
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *mut TrayHostCtx;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                // SAFETY: ptr originated from Box::into_raw in run_tray_host and is reclaimed once here.
                drop(Box::from_raw(ptr));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn run_tray_host(start_minimized: bool) {
    let Some(_instance_guard) = sys_win::acquire_single_instance_or_focus(!start_minimized) else {
        return;
    };

    let engine = Arc::new(DictationEngine::new().expect("Failed to initialize DictationEngine"));
    engine.warm_up_audio();
    let capsule = WinCapsuleHandle::spawn(Arc::clone(&engine));
    engine.set_capsule(capsule);

    // Notify open --ui window whenever a background dictation completes
    let ui_notify_engine = Arc::clone(&engine);
    engine.set_repaint_callback(move || {
        while let Some(ev) = ui_notify_engine.try_recv_event() {
            if matches!(ev, EngineEvent::HistoryAdded(_)) {
                notify_ui_window_reload();
                sys_win::trim_working_set();
            }
        }
    });

    let state = engine.get_state();
    let hotkey_manager = GlobalHotKeyManager::new().ok();
    let mut initial_hotkeys = Vec::new();
    let hotkey_ids = Arc::new(HotkeyIds::new());
    if let Some(mgr) = &hotkey_manager {
        register_all_hotkeys(mgr, &state.settings, &mut initial_hotkeys, &hotkey_ids);
    }

    let hk_engine = Arc::clone(&engine);
    let hk_ids_ref = Arc::clone(&hotkey_ids);
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        let ev_id = event.id();
        let dictate_id = hk_ids_ref.dictate.load(Ordering::Relaxed);
        let fix_hinglish_id = hk_ids_ref.fix_hinglish.load(Ordering::Relaxed);
        let fix_hindi_id = hk_ids_ref.fix_hindi.load(Ordering::Relaxed);
        let fix_english_id = hk_ids_ref.fix_english.load(Ordering::Relaxed);

        if dictate_id != 0 && ev_id == dictate_id {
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
        } else if event.state == HotKeyState::Pressed {
            if fix_hinglish_id != 0 && ev_id == fix_hinglish_id {
                hk_engine.run_text_fix(typex::groq::TextFixMode::Hinglish);
            } else if fix_hindi_id != 0 && ev_id == fix_hindi_id {
                hk_engine.run_text_fix(typex::groq::TextFixMode::Hindi);
            } else if fix_english_id != 0 && ev_id == fix_english_id {
                hk_engine.run_text_fix(typex::groq::TextFixMode::English);
            }
        }
    }));

    let tray = setup_tray();
    if let Some(t) = &tray {
        let open_id = t.open_id.clone();
        let quit_id = t.quit_id.clone();
        let menu_engine = Arc::clone(&engine);
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id == open_id {
                sys_win::post_to_tray_host(WM_APP_SHOW_UI);
            } else if event.id == quit_id {
                menu_engine.cancel_dictation();
                unsafe { PostQuitMessage(0) };
                std::process::exit(0);
            }
        }));

        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if matches!(
                ev,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                sys_win::post_to_tray_host(WM_APP_SHOW_UI);
            }
        }));
    }

    let host_ctx = Box::new(TrayHostCtx {
        engine,
        hotkey_manager,
        registered_hotkeys: std::sync::Mutex::new(initial_hotkeys),
        hotkey_ids,
    });
    let host_ptr = Box::into_raw(host_ctx);

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name: Vec<u16> = "TypeXTrayHostClass\0".encode_utf16().collect();
        let title: Vec<u16> = "TypeX_TrayHost\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_host_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let _hwnd = CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            Some(host_ptr.cast::<c_void>()),
        );
    }

    if !start_minimized {
        spawn_or_focus_ui();
    }
    sys_win::trim_working_set();

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

struct TypeXUiApp {
    engine: Arc<DictationEngine>,
    active_tab: NavTab,
    logo_tex: Option<TextureHandle>,
    text_view: TextViewState,
    history_view: HistoryViewState,
    dictionary_view: DictionaryViewState,
    rules_view: RulesViewState,
    settings_view: SettingsViewState,
    cached_state: typex::store::AppStatePayload,
    icon_applied: bool,
}

impl TypeXUiApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup_fonts(&cc.egui_ctx);
        theme::apply_theme(&cc.egui_ctx);

        let engine = Arc::new(DictationEngine::new().expect("Failed to initialize DictationEngine"));
        let repaint_ctx = cc.egui_ctx.clone();
        engine.set_repaint_callback(move || repaint_ctx.request_repaint());

        let state = engine.get_state();
        let mut text_view = TextViewState::default();
        if let Some(latest) = state.history.first() {
            text_view.scratchpad = latest.cleaned_text.clone();
            text_view.last_target_app = latest.target_app.clone();
        }
        let logo_tex = load_logo_texture(&cc.egui_ctx);
        if state.settings.auto_check_updates || state.settings.auto_update_on_launch {
            engine.check_for_update_after_delay(2);
        }

        Self {
            engine,
            active_tab: NavTab::TextView,
            logo_tex,
            text_view,
            history_view: HistoryViewState::default(),
            dictionary_view: DictionaryViewState::default(),
            rules_view: RulesViewState::default(),
            settings_view: SettingsViewState::default(),
            cached_state: state,
            icon_applied: false,
        }
    }

    fn poll_engine_events(&mut self) {
        while let Some(ev) = self.engine.try_recv_event() {
            match ev {
                EngineEvent::RerunCleanup(res) => {
                    self.text_view.is_rerunning = false;
                    match res {
                        Ok(cleaned) => {
                            self.text_view.scratchpad = cleaned;
                            self.text_view.status_msg = Some(("AI cleanup complete".into(), false));
                        }
                        Err(e) => self.text_view.status_msg = Some((e, true)),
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
                        Err(e) => self.settings_view.status_msg = Some((e, true)),
                    }
                }
                EngineEvent::UpdateCheck(res) => {
                    self.settings_view.checking_update = false;
                    self.settings_view.update_checked_once = true;
                    match res {
                        Ok(Some(info)) => {
                            let should_auto_update = self.cached_state.settings.auto_update_on_launch
                                && !self.settings_view.updating
                                && !self.settings_view.auto_update_triggered;
                            if should_auto_update {
                                self.settings_view.auto_update_triggered = true;
                                self.settings_view.updating = true;
                                self.settings_view.update_downloaded = 0;
                                self.settings_view.update_total = info.asset_size;
                                self.settings_view.update_status = Some((
                                    format!("Auto-updating to v{}...", info.version),
                                    false,
                                ));
                                self.engine.download_and_install_update(info.clone());
                            } else {
                                self.settings_view.update_status = Some((
                                    format!("Update v{} is available.", info.version),
                                    false,
                                ));
                            }
                            self.settings_view.available_update = Some(info);
                        }
                        Ok(None) => {
                            self.settings_view.available_update = None;
                            self.settings_view.update_status =
                                Some(("You're up to date.".into(), false));
                        }
                        Err(e) => {
                            self.settings_view.update_status = Some((e, true));
                        }
                    }
                }
                EngineEvent::UpdateProgress { downloaded, total } => {
                    self.settings_view.update_downloaded = downloaded;
                    self.settings_view.update_total = total;
                }
                EngineEvent::UpdateReady(_) => {
                    self.settings_view.updating = false;
                    self.settings_view.update_status =
                        Some(("Installing update and restarting TypeX...".into(), false));
                    sys_win::post_to_tray_host(WM_APP_QUIT_FOR_UPDATE);
                    std::process::exit(0);
                }
                EngineEvent::UpdateError(err) => {
                    self.settings_view.updating = false;
                    self.settings_view.update_status = Some((err, true));
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for TypeXUiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.icon_applied {
            typex::paste::apply_exe_icon_to_window("TypeX");
            self.icon_applied = true;
        }

        self.poll_engine_events();

        // Only refresh cached state in memory when user interacts — do NOT spam
        // WM_APP_RELOAD_STATE (which reads disk and re-registers the global hotkey).
        if ctx.input(|i| i.pointer.any_released()) {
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
                        if let Some(info) = &self.settings_view.available_update {
                            let badge = egui::Button::new(
                                egui::RichText::new(format!("↑ v{}", info.version))
                                    .color(theme::ON_PRIMARY)
                                    .size(11.0)
                                    .strong(),
                            )
                            .fill(theme::PRIMARY)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(99.0));
                            if ui
                                .add(badge)
                                .on_hover_text("Update available — click to open Settings")
                                .clicked()
                            {
                                self.active_tab = NavTab::Settings;
                            }
                        } else {
                            theme::pill_badge(
                                ui,
                                &format!("v{}", typex::updater::CURRENT_VERSION),
                                theme::BG_CARD,
                                theme::MUTED,
                                theme::HAIRLINE,
                            );
                        }
                    });
                });

                ui.add_space(20.0);

                for tab in NavTab::ALL {
                    let selected = self.active_tab == tab;
                    let row_w = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 36.0), egui::Sense::click());
                    let hovered = resp.hovered();
                    let fill = if selected || hovered {
                        theme::BG_CARD
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let stroke = if selected {
                        Stroke::new(1.0_f32, theme::HAIRLINE_STRONG)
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
                        theme::MUTED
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

                let dictate_btn = egui::Button::new(
                    egui::RichText::new("Dictate")
                        .color(theme::ON_PRIMARY)
                        .size(14.0)
                        .strong(),
                )
                .fill(theme::PRIMARY)
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(theme::RADIUS_CONTROL))
                .min_size(Vec2::new(ui.available_width(), 38.0));

                let btn_clicked = ui
                    .vertical_centered(|ui| ui.add(dictate_btn).clicked())
                    .inner;
                if btn_clicked {
                    sys_win::post_to_tray_host(WM_APP_START_DICTATION);
                }
            });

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
                    if act.hotkey_updated.is_some() {
                        sys_win::post_to_tray_host(WM_APP_RELOAD_STATE);
                    }
                }
            });
    }
}

fn run_ui_window() -> eframe::Result<()> {
    let Some(_ui_guard) = sys_win::acquire_ui_single_instance() else {
        return Ok(());
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1120.0, 740.0])
        .with_min_inner_size([880.0, 600.0]);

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
        Box::new(|cc| Ok(Box::new(TypeXUiApp::new(cc)))),
    )
}

fn main() {
    let is_ui = std::env::args().any(|a| a == "--ui");
    if is_ui {
        let _ = run_ui_window();
    } else {
        let start_minimized = std::env::args().any(|a| a == "--minimized");
        run_tray_host(start_minimized);
    }
}
