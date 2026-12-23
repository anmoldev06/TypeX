use eframe::egui::{self, Vec2};
use typex::engine::DictationEngine;
use typex::store::HistoryEntry;

use crate::theme;

#[derive(Default)]
pub struct TextViewState {
    pub scratchpad: String,
    pub custom_instruction: String,
    pub last_target_app: String,
    pub is_rerunning: bool,
    pub status_msg: Option<(String, bool)>,
}

impl TextViewState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        engine: &DictationEngine,
        history: &[HistoryEntry],
        is_listening: bool,
    ) {
        ui.heading(egui::RichText::new("Text View").color(theme::INK).size(22.0));
        ui.label(
            egui::RichText::new("Dictate into your active app or refine text directly in the scratchpad.")
                .color(theme::MUTED)
                .size(13.0),
        );
        ui.add_space(12.0);

        let total_words: usize = history
            .iter()
            .map(|h| h.cleaned_text.split_whitespace().count())
            .sum();
        let total_dictation_secs: u64 = history.iter().map(|h| h.duration_ms / 1000).sum();
        let typing_secs = (total_words as u64 * 60) / 40;
        let saved_secs = typing_secs.saturating_sub(total_dictation_secs);
        let time_saved_str = if saved_secs >= 3600 {
            format!("{}h {}m", saved_secs / 3600, (saved_secs % 3600) / 60)
        } else if saved_secs >= 60 {
            format!("{}m {}s", saved_secs / 60, saved_secs % 60)
        } else {
            format!("{}s", saved_secs)
        };

        ui.columns(3, |cols| {
            stat_card(&mut cols[0], "Words Dictated", &total_words.to_string());
            stat_card(&mut cols[1], "Time Saved", &time_saved_str);
            stat_card(&mut cols[2], "Dictations", &history.len().to_string());
        });

        ui.add_space(12.0);

        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Scratchpad")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                let word_count = self.scratchpad.split_whitespace().count();
                ui.label(
                    egui::RichText::new(format!("{} words", word_count))
                        .color(theme::MUTED)
                        .size(12.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.scratchpad.is_empty()
                        && ui.add(theme::secondary_button("Clear")).clicked()
                    {
                        self.scratchpad.clear();
                        self.status_msg = None;
                    }
                    if ui
                        .add_enabled(
                            !self.scratchpad.trim().is_empty(),
                            theme::secondary_button("Copy"),
                        )
                        .clicked()
                    {
                        match engine.copy_text(&self.scratchpad) {
                            Ok(()) => {
                                self.status_msg = Some(("Copied to clipboard".into(), false));
                            }
                            Err(e) => {
                                self.status_msg = Some((e, true));
                            }
                        }
                    }
                    if is_listening {
                        if ui.add(theme::danger_button("Stop Dictation")).clicked() {
                            if !typex::sys_win::post_to_tray_host(
                                typex::sys_win::WM_APP_STOP_DICTATION,
                            ) {
                                engine.stop_dictation();
                            }
                        }
                    } else if ui.add(theme::primary_button("Dictate")).clicked() {
                        if !typex::sys_win::post_to_tray_host(
                            typex::sys_win::WM_APP_START_DICTATION,
                        ) {
                            if let Err(e) = engine.start_dictation() {
                                self.status_msg = Some((e, true));
                            }
                        }
                    }
                });
            });

            ui.add_space(8.0);

            let avail_h = (ui.available_height() - 110.0).max(180.0);
            egui::ScrollArea::vertical()
                .max_height(avail_h)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.scratchpad)
                            .desired_width(f32::INFINITY)
                            .desired_rows(12)
                            .hint_text("Your latest dictation will appear here, or type/paste text to clean it with AI...")
                            .text_color(theme::BODY)
                            .frame(true),
                    );
                });

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if self.is_rerunning {
                        "Cleaning..."
                    } else {
                        "Re-run AI Cleanup"
                    };
                    let can_run = !self.is_rerunning && !self.scratchpad.trim().is_empty();
                    if ui
                        .add_enabled(can_run, theme::primary_button(btn_label))
                        .clicked()
                    {
                        self.is_rerunning = true;
                        self.status_msg = None;
                        let inst = self.custom_instruction.trim().to_string();
                        engine.rerun_cleanup(
                            self.scratchpad.clone(),
                            self.last_target_app.clone(),
                            if inst.is_empty() { None } else { Some(inst) },
                        );
                    }

                    let instr_w = ui.available_width().max(160.0);
                    ui.add_sized(
                        Vec2::new(instr_w, 32.0),
                        egui::TextEdit::singleline(&mut self.custom_instruction)
                            .hint_text("Optional cleanup instruction (e.g. 'Make it concise & formal')"),
                    );
                });
            });

            if let Some((msg, is_err)) = &self.status_msg {
                ui.add_space(6.0);
                let color = if *is_err { theme::ROSE } else { theme::EMERALD };
                ui.label(egui::RichText::new(msg).color(color).size(12.5));
            }
        });
    }
}

fn stat_card(ui: &mut egui::Ui, label: &str, value: &str) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(label).color(theme::MUTED).size(12.0));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(value)
                .color(theme::PRIMARY)
                .size(28.0)
                .strong(),
        );
    });
}
