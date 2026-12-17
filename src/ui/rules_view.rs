use eframe::egui::{self, Vec2};
use typex::engine::DictationEngine;
use typex::store::{AppRule, GlobalRules, Settings};

use crate::theme;

#[derive(Default)]
pub struct RulesViewState {
    pub custom_prompt_draft: Option<String>,
    pub cleanup_prompt_draft: Option<String>,
    pub new_process_name: String,
    pub new_app_label: String,
    pub new_instructions: String,
    pub status_msg: Option<(String, bool)>,
}

impl RulesViewState {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        engine: &DictationEngine,
        global_rules: &GlobalRules,
        app_rules: &[AppRule],
        settings: &Settings,
    ) {
        ui.heading(egui::RichText::new("Rules").color(theme::INK).size(22.0));
        ui.label(
            egui::RichText::new("Control global AI cleanup behavior and per-application formatting.")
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
                    egui::RichText::new("Global Rules")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.add_space(8.0);

                let mut rules = global_rules.clone();
                let mut changed = false;

                if ui
                    .checkbox(
                        &mut rules.remove_fillers,
                        "Remove filler words (um, uh, like, you know)",
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut rules.fix_self_corrections,
                        "Fix self-corrections (e.g. 'Tuesday, actually Wednesday' -> 'Wednesday')",
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut rules.auto_format_lists,
                        "Auto-format spoken lists and numbered steps",
                    )
                    .changed()
                {
                    changed = true;
                }

                if changed {
                    if let Err(e) = engine.save_global_rules(rules.clone()) {
                        self.status_msg = Some((e, true));
                    }
                }

                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Custom Global Prompt")
                        .color(theme::BODY)
                        .size(13.0),
                );
                ui.add_space(4.0);

                let draft = self
                    .custom_prompt_draft
                    .get_or_insert_with(|| global_rules.custom_prompt.clone());

                ui.add(
                    egui::TextEdit::multiline(draft)
                        .desired_width(f32::INFINITY)
                        .desired_rows(3)
                        .hint_text("Optional instructions applied to every dictation..."),
                );

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button("Save Prompt")).clicked() {
                        let mut updated = rules;
                        updated.custom_prompt = draft.trim().to_string();
                        match engine.save_global_rules(updated) {
                            Ok(_) => {
                                self.status_msg = Some(("Global rules saved".into(), false));
                            }
                            Err(e) => self.status_msg = Some((e, true)),
                        }
                    }
                });
            });

            ui.add_space(12.0);

            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Per-App Rules")
                        .color(theme::INK)
                        .size(15.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("Override tone or formatting when dictating into specific apps.")
                        .color(theme::MUTED)
                        .size(12.0),
                );
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    let half = ((ui.available_width() - 12.0) * 0.5).max(120.0);
                    ui.add_sized(
                        Vec2::new(half, 32.0),
                        egui::TextEdit::singleline(&mut self.new_process_name)
                            .hint_text("Process name (e.g. Code.exe, slack.exe)"),
                    );
                    ui.add_sized(
                        Vec2::new(half, 32.0),
                        egui::TextEdit::singleline(&mut self.new_app_label)
                            .hint_text("App label (e.g. VS Code, Slack)"),
                    );
                });
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::multiline(&mut self.new_instructions)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .hint_text("Instructions (e.g. 'Keep it casual and concise, no trailing period')"),
                );
                ui.add_space(6.0);
                let can_add = !self.new_process_name.trim().is_empty()
                    && !self.new_instructions.trim().is_empty();
                if ui
                    .add_enabled(can_add, theme::primary_button("Add Rule"))
                    .clicked()
                {
                    let rule = AppRule {
                        id: String::new(),
                        process_name: self.new_process_name.trim().to_string(),
                        app_label: self.new_app_label.trim().to_string(),
                        instructions: self.new_instructions.trim().to_string(),
                        enabled: true,
                    };
                    match engine.upsert_app_rule(rule) {
                        Ok(_) => {
                            self.new_process_name.clear();
                            self.new_app_label.clear();
                            self.new_instructions.clear();
                            self.status_msg = None;
                        }
                        Err(e) => self.status_msg = Some((e, true)),
                    }
                }

                ui.add_space(10.0);

                if app_rules.is_empty() {
                    ui.label(
                        egui::RichText::new("No per-app rules configured.")
                            .color(theme::MUTED)
                            .size(12.5),
                    );
                } else {
                    let mut toggle_rule: Option<AppRule> = None;
                    let mut delete_id: Option<String> = None;

                    for rule in app_rules {
                        theme::soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let title = if rule.app_label.trim().is_empty() {
                                    rule.process_name.as_str()
                                } else {
                                    rule.app_label.as_str()
                                };
                                ui.label(
                                    egui::RichText::new(title)
                                        .color(theme::INK)
                                        .size(13.5)
                                        .strong(),
                                );
                                theme::pill_badge(
                                    ui,
                                    &rule.process_name,
                                    theme::BG_ELEVATED,
                                    theme::PRIMARY,
                                    theme::HAIRLINE_STRONG,
                                );

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add(theme::ghost_button("Delete", theme::ROSE)).clicked() {
                                        delete_id = Some(rule.id.clone());
                                    }
                                    let status_label = if rule.enabled { "Enabled" } else { "Disabled" };
                                    if ui.add(theme::secondary_button(status_label)).clicked() {
                                        let mut updated = rule.clone();
                                        updated.enabled = !updated.enabled;
                                        toggle_rule = Some(updated);
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(&rule.instructions)
                                    .color(theme::BODY)
                                    .size(12.5),
                            );
                        });
                        ui.add_space(6.0);
                    }

                    if let Some(r) = toggle_rule {
                        if let Err(e) = engine.upsert_app_rule(r) {
                            self.status_msg = Some((e, true));
                        }
                    }
                    if let Some(id) = delete_id {
                        if let Err(e) = engine.delete_app_rule(id) {
                            self.status_msg = Some((e, true));
                        }
                    }
                }
            });

            ui.add_space(12.0);

            // AI Cleanup System Prompt Card
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("AI Cleanup System Prompt")
                            .color(theme::INK)
                            .size(15.0)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::secondary_button("Reset to Default")).clicked() {
                            let def = typex::groq::default_cleanup_base_prompt();
                            self.cleanup_prompt_draft = Some(def.clone());
                            let mut updated = settings.clone();
                            updated.cleanup_system_prompt = def;
                            match engine.save_settings(updated) {
                                Ok(()) => {
                                    self.status_msg = Some(("System prompt reset to default".into(), false));
                                }
                                Err(e) => self.status_msg = Some((e, true)),
                            }
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Base instructions sent to the Cleanup LLM. Your rules, dictionary, and snippets are appended automatically.",
                    )
                    .color(theme::MUTED)
                    .size(12.0),
                );
                ui.add_space(8.0);

                let sys_draft = self
                    .cleanup_prompt_draft
                    .get_or_insert_with(|| settings.cleanup_system_prompt.clone());

                ui.add(
                    egui::TextEdit::multiline(sys_draft)
                        .desired_width(f32::INFINITY)
                        .desired_rows(8),
                );
                ui.add_space(8.0);
                if ui.add(theme::primary_button("Save System Prompt")).clicked() {
                    let mut updated = settings.clone();
                    updated.cleanup_system_prompt = sys_draft.trim().to_string();
                    match engine.save_settings(updated) {
                        Ok(()) => {
                            self.status_msg = Some(("AI Cleanup system prompt saved".into(), false));
                        }
                        Err(e) => self.status_msg = Some((e, true)),
                    }
                }
            });
        });
    }
}
