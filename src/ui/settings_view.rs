use eframe::egui::{self, Rounding, Stroke, Vec2};
use typex::engine::DictationEngine;
use typex::store::Settings;

use crate::theme;

const ALL_LANGUAGES: [(&str, &str); 11] = [
    ("en", "English"),
    ("en-IN", "English (India)"),
    ("hi", "Hindi"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("ar", "Arabic"),
    ("pt", "Portuguese"),
    ("ko", "Korean"),
];

const DEFAULT_WHISPER_MODELS: [&str; 2] = [
    "whisper-large-v3-turbo",
    "whisper-large-v3",
];

const DEFAULT_LLM_MODELS: [&str; 2] = [
    "qwen/qwen3.8-27b",
    "llama-3.3-70b-versatile",
];

fn is_chat_llm_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    !lower.contains("whisper")
        && !lower.contains("tts")
        && !lower.contains("orpheus")
        && !lower.contains("playai")
        && !lower.contains("guard")
        && !lower.contains("safeguard")
        && !lower.contains("embed")
        && !lower.contains("rerank")
        && !lower.contains("moderation")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HotkeyTarget {
    Dictate,
    FixHinglish,
    FixHindi,
    FixEnglish,
}

#[derive(Default)]
pub struct SettingsViewState {
    pub draft: Option<Settings>,
    pub show_api_key: bool,
    pub testing_connection: bool,
    pub models_auto_fetched: bool,
    pub live_models: Vec<String>,
    pub input_devices: Option<Vec<String>>,
    pub recording_hotkey: bool,
    pub recording_target: Option<HotkeyTarget>,
    pub status_msg: Option<(String, bool)>,
    pub checking_update: bool,
    pub updating: bool,
    pub update_checked_once: bool,
    pub auto_update_triggered: bool,
    pub available_update: Option<typex::updater::UpdateInfo>,
    pub update_status: Option<(String, bool)>,
    pub update_downloaded: u64,
    pub update_total: u64,
}

pub struct SettingsAction {
    pub hotkey_updated: Option<String>,
}

impl SettingsViewState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        engine: &DictationEngine,
        saved: &Settings,
    ) -> SettingsAction {
        let mut action = SettingsAction {
            hotkey_updated: None,
        };

        let draft = self.draft.get_or_insert_with(|| saved.clone());

        if !self.models_auto_fetched
            && !self.testing_connection
            && self.live_models.is_empty()
            && !draft.groq_api_key.trim().is_empty()
        {
            self.models_auto_fetched = true;
            self.testing_connection = true;
            engine.test_groq_connection(draft.groq_api_key.clone());
        }

        ui.heading(egui::RichText::new("Settings").color(theme::INK).size(22.0));
        ui.label(
            egui::RichText::new("Configure Groq API, models, languages, hotkeys, and pasting behavior.")
                .color(theme::MUTED)
                .size(13.0),
        );
        ui.add_space(12.0);

        if let Some((msg, is_err)) = &self.status_msg {
            let color = if *is_err { theme::ROSE } else { theme::EMERALD };
            ui.label(egui::RichText::new(msg).color(color).size(12.5));
            ui.add_space(6.0);
        }

        if self.recording_hotkey || self.recording_target.is_some() {
            let captured = ui.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                    {
                        if *key == egui::Key::Escape {
                            return Some(Err("Cancelled".to_string()));
                        }
                        if let Some(key_name) = egui_key_to_name(*key) {
                            let mut parts: Vec<&str> = Vec::new();
                            if modifiers.ctrl || modifiers.command {
                                parts.push("CommandOrControl");
                            }
                            if modifiers.alt {
                                parts.push("Alt");
                            }
                            if modifiers.shift {
                                parts.push("Shift");
                            }
                            let spec = if parts.is_empty() {
                                key_name.to_string()
                            } else {
                                format!("{}+{}", parts.join("+"), key_name)
                            };
                            return Some(Ok(spec));
                        }
                    }
                }
                None
            });

            if let Some(res) = captured {
                let target = self.recording_target.unwrap_or(HotkeyTarget::Dictate);
                self.recording_hotkey = false;
                self.recording_target = None;
                if let Ok(spec) = res {
                    match DictationEngine::parse_hotkey(&spec) {
                        Ok(_) => {
                            match target {
                                HotkeyTarget::Dictate => draft.hotkey = spec.clone(),
                                HotkeyTarget::FixHinglish => draft.fix_hotkey_hinglish = spec.clone(),
                                HotkeyTarget::FixHindi => draft.fix_hotkey_hindi = spec.clone(),
                                HotkeyTarget::FixEnglish => draft.fix_hotkey_english = spec.clone(),
                            }
                            if let Err(e) = engine.save_settings(draft.clone()) {
                                self.status_msg = Some((e, true));
                            } else {
                                action.hotkey_updated = Some(spec);
                                self.status_msg = Some(("Hotkey updated".into(), false));
                            }
                        }
                        Err(e) => {
                            self.status_msg = Some((format!("Invalid hotkey: {e}"), true));
                        }
                    }
                }
            }
        }

        let mut save_needed = false;

        egui::ScrollArea::vertical().show(ui, |ui| {
            // 1. Groq API & Models
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Groq API & Models")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.add_space(10.0);

                ui.label(egui::RichText::new("Groq API Key").color(theme::BODY).size(12.5));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let test_label = if self.testing_connection {
                            "Testing..."
                        } else {
                            "Test Connection"
                        };
                        if ui
                            .add_enabled(
                                !self.testing_connection && !draft.groq_api_key.trim().is_empty(),
                                theme::primary_button(test_label),
                            )
                            .clicked()
                        {
                            self.testing_connection = true;
                            self.status_msg = None;
                            let _ = engine.save_settings(draft.clone());
                            engine.test_groq_connection(draft.groq_api_key.clone());
                        }

                        let eye_label = if self.show_api_key { "Hide" } else { "Show" };
                        if ui.add(theme::secondary_button(eye_label)).clicked() {
                            self.show_api_key = !self.show_api_key;
                        }

                        let key_w = ui.available_width().max(160.0);
                        let resp = ui.add_sized(
                            Vec2::new(key_w, 32.0),
                            egui::TextEdit::singleline(&mut draft.groq_api_key)
                                .password(!self.show_api_key)
                                .hint_text("gsk_..."),
                        );
                        if resp.lost_focus() {
                            save_needed = true;
                        }
                    });
                });

                ui.add_space(12.0);

                let has_live = !self.live_models.is_empty();
                let mut whisper_options: Vec<String> = if has_live {
                    self.live_models
                        .iter()
                        .filter(|m| m.to_ascii_lowercase().contains("whisper"))
                        .cloned()
                        .collect()
                } else {
                    DEFAULT_WHISPER_MODELS.iter().map(|s| s.to_string()).collect()
                };
                if has_live && !whisper_options.is_empty() && !whisper_options.contains(&draft.whisper_model) {
                    // Preserve visibility of the stale model while letting user replace it cleanly.
                } else if !has_live && !draft.whisper_model.is_empty() && !whisper_options.contains(&draft.whisper_model) {
                    whisper_options.push(draft.whisper_model.clone());
                }

                let mut llm_options: Vec<String> = if has_live {
                    self.live_models
                        .iter()
                        .filter(|m| is_chat_llm_model(m))
                        .cloned()
                        .collect()
                } else {
                    DEFAULT_LLM_MODELS.iter().map(|s| s.to_string()).collect()
                };
                if !has_live && !draft.llm_model.is_empty() && !llm_options.contains(&draft.llm_model) {
                    llm_options.push(draft.llm_model.clone());
                }

                let whisper_stale = has_live
                    && !draft.whisper_model.is_empty()
                    && !whisper_options.is_empty()
                    && !whisper_options.contains(&draft.whisper_model);
                let llm_stale = has_live
                    && !draft.llm_model.is_empty()
                    && !llm_options.is_empty()
                    && !llm_options.contains(&draft.llm_model);

                ui.columns(2, |cols| {
                    cols[0].label(egui::RichText::new("Whisper Model").color(theme::BODY).size(12.5));
                    cols[0].add_space(4.0);
                    egui::ComboBox::from_id_salt("whisper_model_combo")
                        .width(cols[0].available_width())
                        .selected_text(&draft.whisper_model)
                        .show_ui(&mut cols[0], |ui| {
                            for m in &whisper_options {
                                if ui
                                    .selectable_value(&mut draft.whisper_model, m.clone(), m)
                                    .clicked()
                                {
                                    save_needed = true;
                                }
                            }
                        });
                    if whisper_stale {
                        cols[0].label(
                            egui::RichText::new("Not found in live Groq models — pick one above")
                                .color(theme::ROSE)
                                .size(11.0),
                        );
                    }
                    cols[0].add_space(4.0);
                    if cols[0]
                        .add_sized(
                            Vec2::new(cols[0].available_width(), 28.0),
                            egui::TextEdit::singleline(&mut draft.whisper_model)
                                .hint_text("Custom whisper model"),
                        )
                        .lost_focus()
                    {
                        save_needed = true;
                    }

                    cols[1].label(egui::RichText::new("LLM Cleanup Model").color(theme::BODY).size(12.5));
                    cols[1].add_space(4.0);
                    egui::ComboBox::from_id_salt("llm_model_combo")
                        .width(cols[1].available_width())
                        .selected_text(&draft.llm_model)
                        .show_ui(&mut cols[1], |ui| {
                            for m in &llm_options {
                                if ui
                                    .selectable_value(&mut draft.llm_model, m.clone(), m)
                                    .clicked()
                                {
                                    save_needed = true;
                                }
                            }
                        });
                    if llm_stale {
                        cols[1].label(
                            egui::RichText::new("Not found in live Groq models — pick one above")
                                .color(theme::ROSE)
                                .size(11.0),
                        );
                    }
                    cols[1].add_space(4.0);
                    if cols[1]
                        .add_sized(
                            Vec2::new(cols[1].available_width(), 28.0),
                            egui::TextEdit::singleline(&mut draft.llm_model)
                                .hint_text("Custom LLM model"),
                        )
                        .lost_focus()
                    {
                        save_needed = true;
                    }
                });
            });

            ui.add_space(12.0);

            // 2. Languages
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Languages")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.add_space(8.0);

                ui.label(egui::RichText::new("Active Language").color(theme::BODY).size(12.5));
                ui.add_space(4.0);

                let active_label = if draft.language == "auto" {
                    "Auto (Keep Spoken Language)".to_string()
                } else {
                    ALL_LANGUAGES
                        .iter()
                        .find(|(c, _)| *c == draft.language)
                        .map(|(c, l)| format!("{l} ({c})"))
                        .unwrap_or_else(|| draft.language.clone())
                };

                egui::ComboBox::from_id_salt("active_lang_combo")
                    .width(300.0)
                    .selected_text(active_label)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut draft.language,
                                "auto".to_string(),
                                "Auto (Keep Spoken Language)",
                            )
                            .clicked()
                        {
                            save_needed = true;
                        }
                        for (code, label) in ALL_LANGUAGES {
                            if draft.enabled_languages.iter().any(|c| c == code)
                                && ui
                                    .selectable_value(
                                        &mut draft.language,
                                        code.to_string(),
                                        format!("{label} ({code})"),
                                    )
                                    .clicked()
                            {
                                save_needed = true;
                            }
                        }
                    });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Use Auto to keep spoken Hindi/English as-is. Selecting English forces Whisper to translate Hindi speech into English.",
                    )
                    .color(theme::MUTED)
                    .size(11.5),
                );

                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Allowed Languages (Click to toggle)")
                        .color(theme::BODY)
                        .size(12.5),
                );
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    for (code, label) in ALL_LANGUAGES {
                        let enabled = draft.enabled_languages.iter().any(|c| c == code);
                        let (bg, fg, border) = if enabled {
                            (theme::PRIMARY_DISABLED, theme::INK, theme::PRIMARY)
                        } else {
                            (theme::BG_SOFT, theme::MUTED, theme::HAIRLINE)
                        };
                        let btn = egui::Button::new(egui::RichText::new(label).color(fg).size(12.5))
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, border))
                            .rounding(Rounding::same(theme::RADIUS_CONTROL));
                        if ui.add(btn).clicked() {
                            if enabled {
                                draft.enabled_languages.retain(|c| c != code);
                                if draft.language == code {
                                    draft.language = "auto".to_string();
                                }
                            } else {
                                draft.enabled_languages.push(code.to_string());
                            }
                            save_needed = true;
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // 3. Hotkey & Behavior
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Hotkey & Pasting Behavior")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.add_space(10.0);

                ui.columns(2, |cols| {
                    cols[0].label(egui::RichText::new("Global Hotkey").color(theme::BODY).size(12.5));
                    cols[0].add_space(4.0);
                    let rec_label = if self.recording_hotkey {
                        "Press any key combo... (Esc to cancel)".to_string()
                    } else {
                        draft.hotkey.clone()
                    };
                    let (bg, fg, border) = if self.recording_hotkey {
                        (theme::PRIMARY_DISABLED, theme::INK, theme::PRIMARY)
                    } else {
                        (theme::BG_SOFT, theme::PRIMARY, theme::HAIRLINE_STRONG)
                    };
                    let rec_btn = egui::Button::new(
                        egui::RichText::new(rec_label).color(fg).size(13.0).strong(),
                    )
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, border))
                    .rounding(Rounding::same(theme::RADIUS_CONTROL))
                    .min_size(Vec2::new(cols[0].available_width(), 34.0));
                    if cols[0].add(rec_btn).clicked() {
                        self.recording_hotkey = !self.recording_hotkey;
                    }
                    cols[0].add_space(6.0);
                    cols[0].horizontal(|ui| {
                        for preset in ["Alt+Space", "CommandOrControl+Space", "F9"] {
                            let short = if preset == "CommandOrControl+Space" {
                                "Ctrl+Space"
                            } else {
                                preset
                            };
                            if ui.add(theme::secondary_button(short)).clicked() {
                                self.recording_hotkey = false;
                                draft.hotkey = preset.to_string();
                                if let Err(e) = engine.save_settings(draft.clone()) {
                                    self.status_msg = Some((e, true));
                                } else {
                                    action.hotkey_updated = Some(preset.to_string());
                                    self.status_msg = Some(("Hotkey updated".into(), false));
                                }
                            }
                        }
                    });

                    cols[1].label(egui::RichText::new("Trigger Mode").color(theme::BODY).size(12.5));
                    cols[1].add_space(4.0);
                    cols[1].horizontal(|ui| {
                        if mode_button(ui, "Toggle", draft.hotkey_mode == "toggle") {
                            draft.hotkey_mode = "toggle".to_string();
                            save_needed = true;
                        }
                        if mode_button(ui, "Push to Talk", draft.hotkey_mode == "push_to_talk") {
                            draft.hotkey_mode = "push_to_talk".to_string();
                            save_needed = true;
                        }
                    });
                });

                ui.add_space(14.0);

                toggle_row(
                    ui,
                    "Auto-Paste",
                    "Automatically paste cleaned text into the active window",
                    &mut draft.auto_paste,
                    &mut save_needed,
                );
                toggle_row(
                    ui,
                    "Copy to Clipboard",
                    "Keep the cleaned dictation text on your clipboard",
                    &mut draft.copy_to_clipboard,
                    &mut save_needed,
                );
                toggle_row(
                    ui,
                    "Restore Clipboard",
                    "Restore previous clipboard contents after auto-pasting",
                    &mut draft.restore_clipboard,
                    &mut save_needed,
                );
                toggle_row(
                    ui,
                    "Bypass AI Cleanup",
                    "Output raw Whisper transcript without LLM post-processing",
                    &mut draft.bypass_cleanup,
                    &mut save_needed,
                );
                toggle_row(
                    ui,
                    "Start on Windows Boot",
                    "Launch TypeX minimized to system tray when Windows starts",
                    &mut draft.launch_on_startup,
                    &mut save_needed,
                );
            });

            ui.add_space(12.0);

            // 4. Text Fix Shortcuts (Select text anywhere → Simplify in place via Groq)
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Text Fix Shortcuts (Select & Replace)")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Select text in any app and press a shortcut to fix & replace it using Groq. Terminal windows are blocked automatically.",
                    )
                    .color(theme::MUTED)
                    .size(12.0),
                );
                ui.add_space(8.0);

                let prev_enabled = draft.text_fix_enabled;
                toggle_row(
                    ui,
                    "Enable Text Fix Shortcuts",
                    "Registers the 3 simplify shortcuts below in the background tray host",
                    &mut draft.text_fix_enabled,
                    &mut save_needed,
                );
                if draft.text_fix_enabled != prev_enabled {
                    action.hotkey_updated = Some(draft.fix_hotkey_hinglish.clone());
                }

                let mut changed_fix_hotkey = false;
                text_fix_hotkey_row(
                    ui,
                    "Simplify — English India / Hinglish",
                    HotkeyTarget::FixHinglish,
                    &mut draft.fix_hotkey_hinglish,
                    &mut self.recording_target,
                    &mut self.recording_hotkey,
                    &mut changed_fix_hotkey,
                );
                text_fix_hotkey_row(
                    ui,
                    "Simplify — Hindi (Devanagari)",
                    HotkeyTarget::FixHindi,
                    &mut draft.fix_hotkey_hindi,
                    &mut self.recording_target,
                    &mut self.recording_hotkey,
                    &mut changed_fix_hotkey,
                );
                text_fix_hotkey_row(
                    ui,
                    "Simplify — English",
                    HotkeyTarget::FixEnglish,
                    &mut draft.fix_hotkey_english,
                    &mut self.recording_target,
                    &mut self.recording_hotkey,
                    &mut changed_fix_hotkey,
                );
                if changed_fix_hotkey {
                    save_needed = true;
                    action.hotkey_updated = Some(draft.fix_hotkey_hinglish.clone());
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Simplify System Prompt")
                            .color(theme::BODY)
                            .size(12.5),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::secondary_button("Reset to Default")).clicked() {
                            draft.fix_prompt = typex::groq::default_simplify_prompt();
                            save_needed = true;
                        }
                    });
                });
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut draft.fix_prompt)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    )
                    .lost_focus()
                {
                    save_needed = true;
                }
            });

            ui.add_space(12.0);

            // 5. Audio & Microphone
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Audio & Microphone")
                            .color(theme::INK)
                            .size(15.0)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::secondary_button("Refresh Mics")).clicked() {
                            self.input_devices = Some(typex::audio::list_input_devices());
                        }
                    });
                });
                ui.add_space(8.0);

                let devices = self
                    .input_devices
                    .get_or_insert_with(typex::audio::list_input_devices)
                    .clone();

                ui.label(egui::RichText::new("Input Microphone").color(theme::BODY).size(12.5));
                ui.add_space(4.0);
                let selected_mic = if draft.input_device.trim().is_empty() {
                    "Default System Mic".to_string()
                } else {
                    draft.input_device.clone()
                };
                egui::ComboBox::from_id_salt("mic_device_combo")
                    .width(ui.available_width().min(420.0))
                    .selected_text(selected_mic)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(
                                &mut draft.input_device,
                                String::new(),
                                "Default System Mic",
                            )
                            .clicked()
                        {
                            save_needed = true;
                        }
                        for dev in &devices {
                            if ui
                                .selectable_value(&mut draft.input_device, dev.clone(), dev)
                                .clicked()
                            {
                                save_needed = true;
                            }
                        }
                    });

                ui.add_space(10.0);
                toggle_row(
                    ui,
                    "Trim Leading & Trailing Silence",
                    "Strip quiet edges before uploading to Groq for faster transcription",
                    &mut draft.trim_silence,
                    &mut save_needed,
                );
            });

            ui.add_space(12.0);

            // 5. Backup & Restore
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Backup & Restore")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Export or restore your Dictionary, Snippets, Rules, History, and Settings as JSON.",
                    )
                    .color(theme::MUTED)
                    .size(12.0),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button("Export Backup...")).clicked() {
                        if let Some(path) = typex::sys_win::pick_save_backup_path() {
                            match engine.export_backup(&path) {
                                Ok(()) => {
                                    self.status_msg = Some((
                                        format!("Backup exported to {}", path.display()),
                                        false,
                                    ));
                                }
                                Err(e) => self.status_msg = Some((e, true)),
                            }
                        }
                    }
                    if ui.add(theme::secondary_button("Import Backup...")).clicked() {
                        if let Some(path) = typex::sys_win::pick_open_backup_path() {
                            match engine.import_backup(&path) {
                                Ok(restored) => {
                                    *draft = restored.settings.clone();
                                    action.hotkey_updated = Some(restored.settings.hotkey);
                                    self.status_msg = Some((
                                        format!("Backup imported from {}", path.display()),
                                        false,
                                    ));
                                }
                                Err(e) => self.status_msg = Some((e, true)),
                            }
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // 6. Updates
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Updates")
                            .color(theme::INK)
                            .size(15.0)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::pill_badge(
                            ui,
                            &format!("Current: v{}", typex::updater::CURRENT_VERSION),
                            theme::BG_SOFT,
                            theme::MUTED,
                            theme::HAIRLINE,
                        );
                    });
                });
                ui.add_space(6.0);

                toggle_row(
                    ui,
                    "Auto-check on Open",
                    "Check GitHub Releases once when this window opens (0% background CPU)",
                    &mut draft.auto_check_updates,
                    &mut save_needed,
                );
                toggle_row(
                    ui,
                    "Auto-update on app launch",
                    "Automatically download, verify, and install updates when TypeX opens",
                    &mut draft.auto_update_on_launch,
                    &mut save_needed,
                );

                if let Some((msg, is_err)) = &self.update_status {
                    let color = if *is_err { theme::ROSE } else { theme::EMERALD };
                    ui.label(egui::RichText::new(msg).color(color).size(12.5));
                    ui.add_space(6.0);
                }

                if let Some(info) = &self.available_update {
                    if !info.release_notes.is_empty() {
                        theme::soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new(format!("Release Notes ({})", info.tag))
                                    .color(theme::INK)
                                    .size(12.0)
                                    .strong(),
                            );
                            ui.add_space(2.0);
                            let notes: String = info.release_notes.chars().take(420).collect();
                            ui.label(egui::RichText::new(notes).color(theme::BODY).size(12.0));
                        });
                        ui.add_space(8.0);
                    }
                }

                if self.updating {
                    let frac = if self.update_total > 0 {
                        (self.update_downloaded as f32 / self.update_total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dl_mb = self.update_downloaded as f64 / (1024.0 * 1024.0);
                    let total_mb = self.update_total as f64 / (1024.0 * 1024.0);
                    let label = if self.update_total > 0 {
                        format!("{dl_mb:.1} / {total_mb:.1} MB ({:.0}%)", frac * 100.0)
                    } else {
                        format!("Downloading... {dl_mb:.1} MB")
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .fill(theme::PRIMARY)
                            .text(egui::RichText::new(label).color(theme::INK).size(11.5)),
                    );
                    ui.add_space(8.0);
                }

                let mut start_install: Option<typex::updater::UpdateInfo> = None;
                let releases_url = self
                    .available_update
                    .as_ref()
                    .map(|u| u.html_url.clone())
                    .unwrap_or_else(|| typex::updater::RELEASES_PAGE_URL.to_string());

                ui.horizontal(|ui| {
                    let check_label = if self.checking_update {
                        "Checking..."
                    } else {
                        "Check for Updates"
                    };
                    if ui
                        .add_enabled(
                            !self.checking_update && !self.updating,
                            theme::secondary_button(check_label),
                        )
                        .clicked()
                    {
                        self.checking_update = true;
                        self.update_status = Some(("Checking GitHub Releases...".into(), false));
                        engine.check_for_update();
                    }

                    if let Some(info) = &self.available_update {
                        let btn_label = if self.updating {
                            "Updating...".to_string()
                        } else {
                            format!("Download & Install v{}", info.version)
                        };
                        if ui
                            .add_enabled(!self.updating, theme::primary_button(&btn_label))
                            .clicked()
                        {
                            start_install = Some(info.clone());
                        }
                    }

                    if ui.add(theme::secondary_button("Releases Page")).clicked() {
                        typex::updater::open_url_in_browser(&releases_url);
                    }
                });

                if let Some(info) = start_install {
                    self.updating = true;
                    self.update_downloaded = 0;
                    self.update_total = info.asset_size;
                    self.update_status = Some((
                        "Backing up state.json and downloading installer...".into(),
                        false,
                    ));
                    engine.download_and_install_update(info);
                }
            });
        });

        if save_needed {
            match engine.save_settings(draft.clone()) {
                Ok(()) => {
                    self.status_msg = Some(("Settings saved".into(), false));
                }
                Err(e) => {
                    self.status_msg = Some((e, true));
                }
            }
        }

        action
    }
}

fn text_fix_hotkey_row(
    ui: &mut egui::Ui,
    label: &str,
    target: HotkeyTarget,
    value: &mut String,
    recording_target: &mut Option<HotkeyTarget>,
    recording_hotkey: &mut bool,
    changed: &mut bool,
) {
    let is_recording = *recording_target == Some(target);
    theme::soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(label).color(theme::INK).size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(theme::secondary_button("Clear")).clicked() && !value.is_empty() {
                    value.clear();
                    *changed = true;
                }
                let display = if is_recording {
                    "Press combo... (Esc cancel)".to_string()
                } else if value.trim().is_empty() {
                    "Unassigned".to_string()
                } else {
                    value.replace("CommandOrControl", "Ctrl")
                };
                let (bg, fg, border) = if is_recording {
                    (theme::PRIMARY_DISABLED, theme::INK, theme::PRIMARY)
                } else {
                    (theme::BG_ELEVATED, theme::PRIMARY, theme::HAIRLINE_STRONG)
                };
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(display).color(fg).size(12.0).strong(),
                        )
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .rounding(Rounding::same(theme::RADIUS_CONTROL))
                        .min_size(Vec2::new(170.0, 28.0)),
                    )
                    .clicked()
                {
                    if is_recording {
                        *recording_target = None;
                    } else {
                        *recording_hotkey = false;
                        *recording_target = Some(target);
                    }
                }
            });
        });
    });
    ui.add_space(6.0);
}

fn mode_button(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let (bg, fg, border) = if active {
        (theme::PRIMARY, theme::ON_PRIMARY, theme::PRIMARY)
    } else {
        (theme::BG_ELEVATED, theme::BODY, theme::HAIRLINE)
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(fg).strong())
            .fill(bg)
            .stroke(Stroke::new(1.0_f32, border))
            .rounding(Rounding::same(theme::RADIUS_CONTROL))
            .min_size(Vec2::new(110.0, 34.0)),
    )
    .clicked()
}

fn toggle_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    save_needed: &mut bool,
) {
    theme::soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).color(theme::INK).strong());
                ui.label(egui::RichText::new(subtitle).color(theme::MUTED).size(12.0));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, bg, fg, border) = if *value {
                    ("Enabled", theme::PRIMARY, theme::ON_PRIMARY, theme::PRIMARY)
                } else {
                    ("Disabled", theme::BG_ELEVATED, theme::MUTED, theme::HAIRLINE)
                };
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(label).color(fg).size(12.0).strong())
                            .fill(bg)
                            .stroke(Stroke::new(1.0_f32, border))
                            .rounding(Rounding::same(theme::RADIUS_CONTROL))
                            .min_size(Vec2::new(84.0, 28.0)),
                    )
                    .clicked()
                {
                    *value = !*value;
                    *save_needed = true;
                }
            });
        });
    });
    ui.add_space(6.0);
}

fn egui_key_to_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key::*;
    Some(match key {
        A => "A",
        B => "B",
        C => "C",
        D => "D",
        E => "E",
        F => "F",
        G => "G",
        H => "H",
        I => "I",
        J => "J",
        K => "K",
        L => "L",
        M => "M",
        N => "N",
        O => "O",
        P => "P",
        Q => "Q",
        R => "R",
        S => "S",
        T => "T",
        U => "U",
        V => "V",
        W => "W",
        X => "X",
        Y => "Y",
        Z => "Z",
        Num0 => "0",
        Num1 => "1",
        Num2 => "2",
        Num3 => "3",
        Num4 => "4",
        Num5 => "5",
        Num6 => "6",
        Num7 => "7",
        Num8 => "8",
        Num9 => "9",
        Space => "Space",
        Enter => "Enter",
        Tab => "Tab",
        Backspace => "Backspace",
        Delete => "Delete",
        Insert => "Insert",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        ArrowUp => "ArrowUp",
        ArrowDown => "ArrowDown",
        ArrowLeft => "ArrowLeft",
        ArrowRight => "ArrowRight",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        Minus => "Minus",
        Equals => "Equal",
        OpenBracket => "BracketLeft",
        CloseBracket => "BracketRight",
        Backslash => "Backslash",
        Semicolon => "Semicolon",
        Quote => "Quote",
        Comma => "Comma",
        Period => "Period",
        Slash => "Slash",
        Backtick => "Backquote",
        _ => return None,
    })
}
