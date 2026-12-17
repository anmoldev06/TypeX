use eframe::egui::{self, Rounding, Stroke, Vec2};
use typex::engine::DictationEngine;
use typex::store::Snippet;

use crate::theme;

#[derive(Default)]
pub struct DictionaryViewState {
    pub new_word: String,
    pub new_trigger: String,
    pub new_replacement: String,
    pub status_msg: Option<(String, bool)>,
}

impl DictionaryViewState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        engine: &DictationEngine,
        dictionary: &[String],
        snippets: &[Snippet],
    ) {
        ui.heading(egui::RichText::new("Dictionary & Snippets").color(theme::INK).size(22.0));
        ui.label(
            egui::RichText::new("Teach TypeX custom vocabulary and spoken text expansions.")
                .color(theme::MUTED)
                .size(13.0),
        );
        ui.add_space(12.0);

        if let Some((msg, is_err)) = &self.status_msg {
            let color = if *is_err { theme::ROSE } else { theme::EMERALD };
            ui.label(egui::RichText::new(msg).color(color).size(12.5));
            ui.add_space(6.0);
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Custom Dictionary")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("Names, acronyms, and domain terms biased during transcription & cleanup.")
                        .color(theme::MUTED)
                        .size(12.0),
                );
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    let mut enter_pressed = false;
                    let mut add_clicked = false;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        add_clicked = ui
                            .add_enabled(
                                !self.new_word.trim().is_empty(),
                                theme::primary_button("Add"),
                            )
                            .clicked();

                        let input_w = ui.available_width().max(160.0);
                        let resp = ui.add_sized(
                            Vec2::new(input_w, 32.0),
                            egui::TextEdit::singleline(&mut self.new_word)
                                .hint_text("Add word or phrase (e.g. TypeX, Groq, Kubernetes)"),
                        );
                        enter_pressed =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });

                    if (enter_pressed || add_clicked) && !self.new_word.trim().is_empty() {
                        let word = self.new_word.trim().to_string();
                        match engine.add_dictionary_word(word) {
                            Ok(_) => {
                                self.new_word.clear();
                                self.status_msg = None;
                            }
                            Err(e) => self.status_msg = Some((e, true)),
                        }
                    }
                });

                ui.add_space(10.0);

                if dictionary.is_empty() {
                    ui.label(
                        egui::RichText::new("No custom words yet.")
                            .color(theme::MUTED)
                            .size(12.5),
                    );
                } else {
                    let mut remove_word: Option<String> = None;
                    ui.horizontal_wrapped(|ui| {
                        for word in dictionary {
                            egui::Frame::none()
                                .fill(theme::BG_ELEVATED)
                                .stroke(Stroke::new(1.0_f32, theme::HAIRLINE_STRONG))
                                .rounding(Rounding::same(99.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.label(
                                            egui::RichText::new(word)
                                                .color(theme::INK)
                                                .size(12.5),
                                        );
                                        let x_btn = egui::Button::new(
                                            egui::RichText::new("×")
                                                .color(theme::MUTED)
                                                .size(13.0),
                                        )
                                        .fill(egui::Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::splat(16.0));
                                        if ui.add(x_btn).clicked() {
                                            remove_word = Some(word.clone());
                                        }
                                    });
                                });
                        }
                    });
                    if let Some(w) = remove_word {
                        if let Err(e) = engine.delete_dictionary_word(w) {
                            self.status_msg = Some((e, true));
                        }
                    }
                }
            });

            ui.add_space(12.0);

            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Voice Snippets")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("Say a trigger phrase and expand it into a full template automatically.")
                        .color(theme::MUTED)
                        .size(12.0),
                );
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    let mut add_clicked = false;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_add = !self.new_trigger.trim().is_empty()
                            && !self.new_replacement.trim().is_empty();
                        add_clicked = ui
                            .add_enabled(can_add, theme::primary_button("Add"))
                            .clicked();

                        let rem = ui.available_width().max(240.0);
                        let repl_w = (rem * 0.62).max(140.0);
                        let trig_w = (rem - repl_w - 10.0).max(100.0);
                        ui.add_sized(
                            Vec2::new(repl_w, 32.0),
                            egui::TextEdit::singleline(&mut self.new_replacement)
                                .hint_text("Replacement text"),
                        );
                        ui.add_sized(
                            Vec2::new(trig_w, 32.0),
                            egui::TextEdit::singleline(&mut self.new_trigger)
                                .hint_text("Trigger (e.g. my email)"),
                        );
                    });

                    if add_clicked {
                        let snip = Snippet {
                            id: String::new(),
                            trigger: self.new_trigger.trim().to_string(),
                            replacement: self.new_replacement.clone(),
                            enabled: true,
                        };
                        match engine.upsert_snippet(snip) {
                            Ok(_) => {
                                self.new_trigger.clear();
                                self.new_replacement.clear();
                                self.status_msg = None;
                            }
                            Err(e) => self.status_msg = Some((e, true)),
                        }
                    }
                });

                ui.add_space(10.0);

                if snippets.is_empty() {
                    ui.label(
                        egui::RichText::new("No snippets yet.")
                            .color(theme::MUTED)
                            .size(12.5),
                    );
                } else {
                    let mut toggle_snip: Option<Snippet> = None;
                    let mut delete_id: Option<String> = None;

                    for snip in snippets {
                        theme::soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&snip.trigger)
                                        .color(theme::PRIMARY)
                                        .size(13.5)
                                        .strong(),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(theme::ghost_button("Delete", theme::ROSE)).clicked() {
                                        delete_id = Some(snip.id.clone());
                                    }
                                    let status_label = if snip.enabled { "Enabled" } else { "Disabled" };
                                    if ui.add(theme::secondary_button(status_label)).clicked() {
                                        let mut updated = snip.clone();
                                        updated.enabled = !updated.enabled;
                                        toggle_snip = Some(updated);
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(&snip.replacement)
                                    .color(theme::BODY)
                                    .size(12.5),
                            );
                        });
                        ui.add_space(6.0);
                    }

                    if let Some(s) = toggle_snip {
                        if let Err(e) = engine.upsert_snippet(s) {
                            self.status_msg = Some((e, true));
                        }
                    }
                    if let Some(id) = delete_id {
                        if let Err(e) = engine.delete_snippet(id) {
                            self.status_msg = Some((e, true));
                        }
                    }
                }
            });
        });
    }
}
