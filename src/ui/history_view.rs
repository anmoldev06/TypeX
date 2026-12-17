use std::collections::HashSet;

use eframe::egui::{self, Vec2};
use typex::engine::DictationEngine;
use typex::store::HistoryEntry;

use crate::theme;

#[derive(Default)]
pub struct HistoryViewState {
    pub search_query: String,
    pub show_raw_ids: HashSet<String>,
    pub status_msg: Option<(String, bool)>,
}

impl HistoryViewState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        engine: &DictationEngine,
        history: &[HistoryEntry],
    ) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.heading(egui::RichText::new("History").color(theme::INK).size(22.0));
                ui.label(
                    egui::RichText::new("Search past dictations, inspect raw transcripts, or copy results.")
                        .color(theme::MUTED)
                        .size(13.0),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !history.is_empty() && ui.add(theme::danger_button("Clear All")).clicked() {
                    match engine.clear_history() {
                        Ok(()) => self.status_msg = Some(("History cleared".into(), false)),
                        Err(e) => self.status_msg = Some((e, true)),
                    }
                }
            });
        });

        ui.add_space(12.0);

        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new(ui.available_width(), 32.0),
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search history by text or target app..."),
            );
        });

        if let Some((msg, is_err)) = &self.status_msg {
            ui.add_space(6.0);
            let color = if *is_err { theme::ROSE } else { theme::EMERALD };
            ui.label(egui::RichText::new(msg).color(color).size(12.5));
        }

        ui.add_space(10.0);

        let query = self.search_query.trim().to_lowercase();
        let filtered: Vec<&HistoryEntry> = history
            .iter()
            .filter(|entry| {
                if query.is_empty() {
                    return true;
                }
                entry.cleaned_text.to_lowercase().contains(&query)
                    || entry.raw_text.to_lowercase().contains(&query)
                    || entry.target_app.to_lowercase().contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    let empty_text = if history.is_empty() {
                        "No dictations yet. Press your hotkey or click Dictate to get started."
                    } else {
                        "No matching history entries found."
                    };
                    ui.label(egui::RichText::new(empty_text).color(theme::MUTED).size(13.5));
                    ui.add_space(24.0);
                });
            });
            return;
        }

        let mut delete_id: Option<String> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in filtered {
                let showing_raw = self.show_raw_ids.contains(&entry.id);
                let display_text = if showing_raw {
                    &entry.raw_text
                } else {
                    &entry.cleaned_text
                };

                theme::card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let app_label = if entry.target_app.trim().is_empty() {
                            "Scratchpad"
                        } else {
                            entry.target_app.as_str()
                        };
                        theme::pill_badge(
                            ui,
                            app_label,
                            theme::BG_ELEVATED,
                            theme::PRIMARY,
                            theme::HAIRLINE_STRONG,
                        );
                        ui.label(
                            egui::RichText::new(&entry.timestamp)
                                .color(theme::MUTED)
                                .size(11.5),
                        );
                        ui.label(
                            egui::RichText::new(format!("{:.1}s", entry.duration_ms as f32 / 1000.0))
                                .color(theme::MUTED)
                                .size(11.5),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(theme::ghost_button("Delete", theme::ROSE))
                                .clicked()
                            {
                                delete_id = Some(entry.id.clone());
                            }
                            if ui.add(theme::secondary_button("Copy")).clicked() {
                                match engine.copy_text(display_text) {
                                    Ok(()) => {
                                        self.status_msg = Some(("Copied to clipboard".into(), false));
                                    }
                                    Err(e) => {
                                        self.status_msg = Some((e, true));
                                    }
                                }
                            }
                            let toggle_label = if showing_raw { "Cleaned" } else { "Raw" };
                            if ui.add(theme::secondary_button(toggle_label)).clicked() {
                                if showing_raw {
                                    self.show_raw_ids.remove(&entry.id);
                                } else {
                                    self.show_raw_ids.insert(entry.id.clone());
                                }
                            }
                        });
                    });

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(display_text)
                            .color(theme::BODY)
                            .size(13.5),
                    );
                });
                ui.add_space(8.0);
            }
        });

        if let Some(id) = delete_id {
            if let Err(e) = engine.delete_history_entry(id) {
                self.status_msg = Some((e, true));
            }
        }
    }
}
