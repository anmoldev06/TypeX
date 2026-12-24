use crate::audio::AudioRecorder;
use crate::groq;
use crate::paste::{self, TargetWindow};
use crate::store::{AppRule, AppStatePayload, AppStore, GlobalRules, HistoryEntry, Settings, Snippet};
use crate::sys_win;
use crate::updater::{self, UpdateInfo};
use chrono::Utc;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use reqwest::Client;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn generate_id(prefix: &str) -> String {
    let ts = Utc::now().timestamp_millis();
    let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{ts}-{seq}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapsulePhase {
    Idle,
    Listening,
    Transcribing,
    Cleaning,
    Done,
    Error,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Level(f32),
    CapsuleState {
        phase: CapsulePhase,
        message: Option<String>,
        app_name: Option<String>,
    },
    HistoryAdded(HistoryEntry),
    RerunCleanup(Result<String, String>),
    TestConnection(Result<Vec<String>, String>),
    UpdateCheck(Result<Option<UpdateInfo>, String>),
    UpdateProgress {
        downloaded: u64,
        total: u64,
    },
    UpdateReady(std::path::PathBuf),
    UpdateError(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DictationPhase {
    Idle,
    Listening,
    Processing,
}

struct DictationSession {
    phase: DictationPhase,
    target: Option<TargetWindow>,
    generation: u64,
}

impl Default for DictationSession {
    fn default() -> Self {
        Self {
            phase: DictationPhase::Idle,
            target: None,
            generation: 0,
        }
    }
}

struct EngineCore {
    http: Client,
    store: AppStore,
    recorder: AudioRecorder,
    dictation: Mutex<DictationSession>,
    event_tx: UnboundedSender<EngineEvent>,
    capsule: Mutex<Option<crate::win_capsule::WinCapsuleHandle>>,
    repaint_cb: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

impl EngineCore {
    fn notify_ui(&self) {
        if let Ok(guard) = self.repaint_cb.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }

    fn emit_capsule_state(
        &self,
        phase: CapsulePhase,
        message: Option<String>,
        app_name: Option<String>,
    ) {
        if let Ok(guard) = self.capsule.lock() {
            if let Some(cap) = guard.as_ref() {
                cap.set_phase(phase.clone(), message.clone(), app_name.clone());
            }
        }
        let _ = self.event_tx.send(EngineEvent::CapsuleState {
            phase,
            message,
            app_name,
        });
        self.notify_ui();
    }

    fn schedule_idle_reset(self: &Arc<Self>, generation: u64, delay_ms: u64) {
        let core = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            let should_reset = core
                .dictation
                .lock()
                .map(|d| d.generation == generation && d.phase == DictationPhase::Idle)
                .unwrap_or(false);
            if should_reset {
                core.emit_capsule_state(CapsulePhase::Idle, None, None);
            }
        });
    }
}

pub struct DictationEngine {
    runtime: Runtime,
    core: Arc<EngineCore>,
    event_rx: Mutex<UnboundedReceiver<EngineEvent>>,
}

impl DictationEngine {
    pub fn new() -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("typex-worker")
            .enable_all()
            .build()
            .map_err(|e| format!("Failed to create Tokio runtime: {e}"))?;
        let http = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());
        let store = AppStore::load();
        let recorder = AudioRecorder::new();
        let (event_tx, event_rx) = mpsc::unbounded_channel();

        let core = Arc::new(EngineCore {
            http,
            store,
            recorder,
            dictation: Mutex::new(DictationSession::default()),
            event_tx,
            capsule: Mutex::new(None),
            repaint_cb: Mutex::new(None),
        });

        Ok(Self {
            runtime,
            core,
            event_rx: Mutex::new(event_rx),
        })
    }

    pub fn set_capsule(&self, cap: crate::win_capsule::WinCapsuleHandle) {
        if let Ok(mut guard) = self.core.capsule.lock() {
            *guard = Some(cap);
        }
    }

    pub fn set_repaint_callback(&self, cb: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut guard) = self.core.repaint_cb.lock() {
            *guard = Some(Box::new(cb));
        }
    }

    pub fn try_recv_event(&self) -> Option<EngineEvent> {
        self.event_rx.lock().ok()?.try_recv().ok()
    }

    pub fn get_state(&self) -> AppStatePayload {
        self.core
            .store
            .data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn reload_from_disk(&self) -> Settings {
        let fresh = AppStore::load();
        let fresh_payload = fresh
            .data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Ok(mut guard) = self.core.store.data.lock() {
            *guard = fresh_payload.clone();
        }
        fresh_payload.settings
    }

    pub fn save_settings(&self, settings: Settings) -> Result<(), String> {
        sys_win::set_launch_on_startup(settings.launch_on_startup)?;
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.settings = settings;
        self.core.store.save_payload(&data)
    }

    pub fn export_backup(&self, path: &std::path::Path) -> Result<(), String> {
        self.core.store.export_backup(path)
    }

    pub fn import_backup(&self, path: &std::path::Path) -> Result<AppStatePayload, String> {
        let state = self.core.store.import_backup(path)?;
        let _ = sys_win::set_launch_on_startup(state.settings.launch_on_startup);
        Ok(state)
    }

    pub fn add_dictionary_word(&self, word: String) -> Result<Vec<String>, String> {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return Err("Dictionary word cannot be empty".to_string());
        }

        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        if !data
            .dictionary
            .iter()
            .any(|w| w.eq_ignore_ascii_case(trimmed))
        {
            data.dictionary.push(trimmed.to_string());
            self.core.store.save_payload(&data)?;
        }
        Ok(data.dictionary.clone())
    }

    pub fn delete_dictionary_word(&self, word: String) -> Result<Vec<String>, String> {
        let trimmed = word.trim();
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.dictionary.retain(|w| w != trimmed);
        self.core.store.save_payload(&data)?;
        Ok(data.dictionary.clone())
    }

    pub fn upsert_snippet(&self, mut snippet: Snippet) -> Result<Vec<Snippet>, String> {
        if snippet.id.trim().is_empty() {
            snippet.id = generate_id("snip");
        }

        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        if let Some(existing) = data.snippets.iter_mut().find(|s| s.id == snippet.id) {
            *existing = snippet;
        } else {
            data.snippets.push(snippet);
        }
        self.core.store.save_payload(&data)?;
        Ok(data.snippets.clone())
    }

    pub fn delete_snippet(&self, id: String) -> Result<Vec<Snippet>, String> {
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.snippets.retain(|s| s.id != id);
        self.core.store.save_payload(&data)?;
        Ok(data.snippets.clone())
    }

    pub fn save_global_rules(&self, rules: GlobalRules) -> Result<GlobalRules, String> {
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.global_rules = rules.clone();
        self.core.store.save_payload(&data)?;
        Ok(rules)
    }

    pub fn upsert_app_rule(&self, mut rule: AppRule) -> Result<Vec<AppRule>, String> {
        if rule.id.trim().is_empty() {
            rule.id = generate_id("app");
        }

        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        if let Some(existing) = data.app_rules.iter_mut().find(|r| r.id == rule.id) {
            *existing = rule;
        } else {
            data.app_rules.push(rule);
        }
        self.core.store.save_payload(&data)?;
        Ok(data.app_rules.clone())
    }

    pub fn delete_app_rule(&self, id: String) -> Result<Vec<AppRule>, String> {
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.app_rules.retain(|r| r.id != id);
        self.core.store.save_payload(&data)?;
        Ok(data.app_rules.clone())
    }

    pub fn delete_history_entry(&self, id: String) -> Result<Vec<HistoryEntry>, String> {
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.history.retain(|h| h.id != id);
        self.core.store.save_payload(&data)?;
        Ok(data.history.clone())
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let mut data = self
            .core
            .store
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        data.history.clear();
        self.core.store.save_payload(&data)
    }

    pub fn copy_text(&self, text: &str) -> Result<(), String> {
        paste::write_clipboard_text(text)
    }

    pub fn run_text_fix(&self, mode: groq::TextFixMode) {
        let target = paste::capture_foreground_window();
        // Refuse TypeX's own UI window and terminal windows (where Ctrl+C interrupts processes).
        if target.process_name.eq_ignore_ascii_case("typex.exe") {
            return;
        }
        let class_name = paste::foreground_window_class(target.hwnd);
        if paste::is_terminal_window(&class_name) {
            self.core.emit_capsule_state(
                CapsulePhase::Error,
                Some("Not supported in terminals".into()),
                Some(target.process_name),
            );
            let core = Arc::clone(&self.core);
            self.runtime.spawn(async move {
                core.schedule_idle_reset(0, 2200);
            });
            return;
        }

        let generation = {
            let Ok(mut session) = self.core.dictation.lock() else {
                return;
            };
            if session.phase != DictationPhase::Idle {
                self.core.emit_capsule_state(
                    CapsulePhase::Error,
                    Some("Still working...".into()),
                    None,
                );
                return;
            }
            session.phase = DictationPhase::Processing;
            session.target = Some(target.clone());
            session.generation = session.generation.wrapping_add(1);
            session.generation
        };

        let snapshot = self.get_state();
        let core = Arc::clone(&self.core);
        let app_name_opt = if target.process_name.is_empty() {
            None
        } else {
            Some(target.process_name.clone())
        };

        self.runtime.spawn(async move {
            core.emit_capsule_state(
                CapsulePhase::Cleaning,
                Some(format!("Fixing ({})...", mode.label())),
                app_name_opt.clone(),
            );

            let (selected, original_clipboard) = match paste::capture_selection_via_copy().await {
                Ok(res) => res,
                Err(err) => {
                    if let Ok(mut s) = core.dictation.lock() {
                        s.phase = DictationPhase::Idle;
                        s.target = None;
                    }
                    core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                    core.schedule_idle_reset(generation, 2200);
                    return;
                }
            };

            if selected.chars().count() > 8000 {
                if let Some(prev) = &original_clipboard {
                    let _ = paste::write_clipboard_text(prev);
                }
                if let Ok(mut s) = core.dictation.lock() {
                    s.phase = DictationPhase::Idle;
                    s.target = None;
                }
                core.emit_capsule_state(
                    CapsulePhase::Error,
                    Some("Selection too long (8000 char max)".into()),
                    app_name_opt,
                );
                core.schedule_idle_reset(generation, 2400);
                return;
            }

            let fixed = match groq::simplify_text(
                &core.http,
                &snapshot.settings.groq_api_key,
                &snapshot.settings.llm_model,
                &snapshot.settings.fix_prompt,
                mode,
                &selected,
            )
            .await
            {
                Ok(text) => text,
                Err(err) => {
                    if let Some(prev) = &original_clipboard {
                        let _ = paste::write_clipboard_text(prev);
                    }
                    if let Ok(mut s) = core.dictation.lock() {
                        s.phase = DictationPhase::Idle;
                        s.target = None;
                    }
                    core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                    core.schedule_idle_reset(generation, 2600);
                    return;
                }
            };

            match paste::replace_selection_if_focused(&fixed, target.hwnd).await {
                Ok(true) => {
                    core.emit_capsule_state(
                        CapsulePhase::Done,
                        Some(format!("Fixed ({})", mode.label())),
                        app_name_opt,
                    );
                }
                Ok(false) => {
                    core.emit_capsule_state(
                        CapsulePhase::Done,
                        Some("Copied (window changed)".into()),
                        app_name_opt,
                    );
                }
                Err(err) => {
                    if let Some(prev) = &original_clipboard {
                        let _ = paste::write_clipboard_text(prev);
                    }
                    core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                }
            }

            if let Ok(mut s) = core.dictation.lock() {
                s.phase = DictationPhase::Idle;
                s.target = None;
            }
            core.schedule_idle_reset(generation, 1400);
        });
    }

    pub fn warm_up_audio(&self) {
        let mic = self.get_state().settings.input_device;
        let preferred = if mic.trim().is_empty() {
            None
        } else {
            Some(mic.as_str())
        };
        self.core.recorder.warm_up(preferred);
    }

    pub fn start_dictation(&self) -> Result<(), String> {
        let target = paste::capture_foreground_window();
        let app_name = if target.process_name.is_empty() {
            None
        } else {
            Some(target.process_name.clone())
        };

        let settings = self.get_state().settings;

        let generation = {
            let mut session = self
                .core
                .dictation
                .lock()
                .map_err(|_| "Dictation session lock poisoned".to_string())?;
            if session.phase != DictationPhase::Idle {
                return Err("Dictation is already active".to_string());
            }
            session.phase = DictationPhase::Listening;
            session.target = Some(target);
            session.generation = session.generation.wrapping_add(1);
            session.generation
        };

        let cap_opt = self
            .core
            .capsule
            .lock()
            .ok()
            .and_then(|g| g.clone());
        let preferred_mic = if settings.input_device.trim().is_empty() {
            None
        } else {
            Some(settings.input_device.as_str())
        };
        if let Err(err) = self.core.recorder.start(preferred_mic, move |level| {
            if let Some(cap) = &cap_opt {
                cap.set_level(level);
            }
        }) {
            if let Ok(mut session) = self.core.dictation.lock() {
                session.phase = DictationPhase::Idle;
                session.target = None;
            }
            self.core
                .emit_capsule_state(CapsulePhase::Error, Some(err.clone()), None);
            let core = Arc::clone(&self.core);
            self.runtime.spawn(async move {
                core.schedule_idle_reset(generation, 2000);
            });
            return Err(err);
        }

        self.core
            .emit_capsule_state(CapsulePhase::Listening, None, app_name);
        Ok(())
    }

    pub fn stop_dictation(&self) {
        let (target, generation) = {
            let Ok(mut session) = self.core.dictation.lock() else {
                return;
            };
            if session.phase != DictationPhase::Listening {
                return;
            }
            session.phase = DictationPhase::Processing;
            (session.target.clone(), session.generation)
        };

        let trim_silence = self.get_state().settings.trim_silence;
        let core = Arc::clone(&self.core);
        self.runtime.spawn(async move {
            let target_app = target
                .as_ref()
                .map(|t| t.process_name.clone())
                .unwrap_or_default();
            let app_name_opt = if target_app.is_empty() {
                None
            } else {
                Some(target_app.clone())
            };

            let core_stop = Arc::clone(&core);
            let recorded =
                match tokio::task::spawn_blocking(move || core_stop.recorder.stop(trim_silence))
                    .await
            {
                Ok(Ok(r)) => r,
                Ok(Err(err)) => {
                    if let Ok(mut session) = core.dictation.lock() {
                        session.phase = DictationPhase::Idle;
                        session.target = None;
                    }
                    core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                    core.schedule_idle_reset(generation, 2000);
                    return;
                }
                Err(e) => {
                    if let Ok(mut session) = core.dictation.lock() {
                        session.phase = DictationPhase::Idle;
                        session.target = None;
                    }
                    core.emit_capsule_state(
                        CapsulePhase::Error,
                        Some(format!("Audio stop task failed: {e}")),
                        app_name_opt,
                    );
                    core.schedule_idle_reset(generation, 2000);
                    return;
                }
            };

            let snapshot = match core.store.data.lock() {
                Ok(g) => g.clone(),
                Err(_) => {
                    if let Ok(mut session) = core.dictation.lock() {
                        session.phase = DictationPhase::Idle;
                        session.target = None;
                    }
                    core.emit_capsule_state(
                        CapsulePhase::Error,
                        Some("Store lock poisoned".to_string()),
                        app_name_opt,
                    );
                    core.schedule_idle_reset(generation, 2000);
                    return;
                }
            };

            core.emit_capsule_state(CapsulePhase::Transcribing, None, app_name_opt.clone());

            let raw_text = match groq::transcribe_audio(
                &core.http,
                &snapshot.settings.groq_api_key,
                &snapshot.settings.whisper_model,
                &snapshot.settings.language,
                &snapshot.settings.enabled_languages,
                &snapshot.dictionary,
                recorded.wav_bytes,
            )
            .await
            {
                Ok(t) => t,
                Err(err) => {
                    if let Ok(mut session) = core.dictation.lock() {
                        session.phase = DictationPhase::Idle;
                        session.target = None;
                    }
                    core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                    core.schedule_idle_reset(generation, 2400);
                    return;
                }
            };

            let cleaned_text = if snapshot.settings.bypass_cleanup || raw_text.trim().is_empty() {
                groq::apply_snippets_fallback(&raw_text, &snapshot.snippets)
            } else {
                core.emit_capsule_state(CapsulePhase::Cleaning, None, app_name_opt.clone());
                match groq::cleanup_text(
                    &core.http,
                    &snapshot.settings.groq_api_key,
                    &snapshot.settings.llm_model,
                    &raw_text,
                    &target_app,
                    &snapshot.settings.language,
                    &snapshot.settings.enabled_languages,
                    &snapshot.settings.cleanup_system_prompt,
                    &snapshot.global_rules,
                    &snapshot.app_rules,
                    &snapshot.dictionary,
                    &snapshot.snippets,
                    None,
                )
                .await
                {
                    Ok(c) => c,
                    Err(err) => {
                        if let Ok(mut session) = core.dictation.lock() {
                            session.phase = DictationPhase::Idle;
                            session.target = None;
                        }
                        core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                        core.schedule_idle_reset(generation, 2400);
                        return;
                    }
                }
            };

            let entry = HistoryEntry {
                id: generate_id("hist"),
                timestamp: Utc::now().to_rfc3339(),
                raw_text,
                cleaned_text: cleaned_text.clone(),
                target_app: target_app.clone(),
                duration_ms: recorded.duration_ms,
                whisper_model: snapshot.settings.whisper_model.clone(),
                llm_model: if snapshot.settings.bypass_cleanup {
                    "bypassed".to_string()
                } else {
                    snapshot.settings.llm_model.clone()
                },
            };

            let save_res = {
                match core.store.data.lock() {
                    Ok(mut data) => {
                        data.history.insert(0, entry.clone());
                        if data.history.len() > 500 {
                            data.history.truncate(500);
                        }
                        core.store.save_payload(&data)
                    }
                    Err(_) => Err("Store lock poisoned".to_string()),
                }
            };

            if let Err(err) = save_res {
                if let Ok(mut session) = core.dictation.lock() {
                    session.phase = DictationPhase::Idle;
                    session.target = None;
                }
                core.emit_capsule_state(CapsulePhase::Error, Some(err), app_name_opt);
                core.schedule_idle_reset(generation, 2400);
                return;
            }

            if snapshot.settings.auto_paste && !cleaned_text.is_empty() {
                let should_restore =
                    snapshot.settings.restore_clipboard && !snapshot.settings.copy_to_clipboard;
                if let Err(_err) =
                    paste::paste_text(&cleaned_text, target.as_ref(), should_restore).await
                {
                    if snapshot.settings.copy_to_clipboard {
                        let _ = paste::write_clipboard_text(&cleaned_text);
                    }
                }
            } else if snapshot.settings.copy_to_clipboard && !cleaned_text.is_empty() {
                let _ = paste::write_clipboard_text(&cleaned_text);
            }

            if let Ok(mut session) = core.dictation.lock() {
                session.phase = DictationPhase::Idle;
                session.target = None;
            }

            let _ = core.event_tx.send(EngineEvent::HistoryAdded(entry));
            core.notify_ui();
            core.emit_capsule_state(CapsulePhase::Done, None, app_name_opt);
            core.schedule_idle_reset(generation, 1200);
        });
    }

    pub fn cancel_dictation(&self) {
        self.core.recorder.cancel();
        if let Ok(mut session) = self.core.dictation.lock() {
            session.phase = DictationPhase::Idle;
            session.target = None;
            session.generation = session.generation.wrapping_add(1);
        }
        self.core
            .emit_capsule_state(CapsulePhase::Idle, None, None);
    }

    pub fn toggle_dictation(&self) {
        let phase = self
            .core
            .dictation
            .lock()
            .map(|d| d.phase)
            .unwrap_or(DictationPhase::Idle);
        match phase {
            DictationPhase::Idle => {
                let _ = self.start_dictation();
            }
            DictationPhase::Listening => {
                self.stop_dictation();
            }
            DictationPhase::Processing => {}
        }
    }

    pub fn is_listening(&self) -> bool {
        self.core
            .dictation
            .lock()
            .map(|d| d.phase == DictationPhase::Listening)
            .unwrap_or(false)
    }

    pub fn rerun_cleanup(
        &self,
        raw_text: String,
        target_app: String,
        custom_instruction: Option<String>,
    ) {
        let core = Arc::clone(&self.core);
        self.runtime.spawn(async move {
            let snapshot = match core.store.data.lock() {
                Ok(g) => g.clone(),
                Err(_) => {
                    let _ = core
                        .event_tx
                        .send(EngineEvent::RerunCleanup(Err("Store lock poisoned".to_string())));
                    return;
                }
            };

            let res = groq::cleanup_text(
                &core.http,
                &snapshot.settings.groq_api_key,
                &snapshot.settings.llm_model,
                &raw_text,
                &target_app,
                &snapshot.settings.language,
                &snapshot.settings.enabled_languages,
                &snapshot.settings.cleanup_system_prompt,
                &snapshot.global_rules,
                &snapshot.app_rules,
                &snapshot.dictionary,
                &snapshot.snippets,
                custom_instruction.as_deref(),
            )
            .await;

            let _ = core.event_tx.send(EngineEvent::RerunCleanup(res));
            core.notify_ui();
        });
    }

    pub fn test_groq_connection(&self, api_key: String) {
        let core = Arc::clone(&self.core);
        self.runtime.spawn(async move {
            let res = groq::test_connection(&core.http, &api_key).await;
            let _ = core.event_tx.send(EngineEvent::TestConnection(res));
            core.notify_ui();
        });
    }

    pub fn check_for_update(&self) {
        self.check_for_update_after_delay(0);
    }

    pub fn check_for_update_after_delay(&self, delay_secs: u64) {
        let core = Arc::clone(&self.core);
        self.runtime.spawn(async move {
            if delay_secs > 0 {
                tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            }
            let res = updater::check_latest_release(&core.http).await;
            let _ = core.event_tx.send(EngineEvent::UpdateCheck(res));
            core.notify_ui();
        });
    }

    pub fn download_and_install_update(&self, info: UpdateInfo) {
        let core = Arc::clone(&self.core);
        self.runtime.spawn(async move {
            if let Err(err) = core.store.backup_before_update() {
                let _ = core.event_tx.send(EngineEvent::UpdateError(err));
                core.notify_ui();
                return;
            }

            let tx = core.event_tx.clone();
            let last_pct = std::sync::atomic::AtomicU64::new(u64::MAX);
            let res = updater::download_installer(&core.http, &info, |downloaded, total| {
                let bucket = downloaded
                    .saturating_mul(100)
                    .checked_div(total)
                    .unwrap_or(downloaded / (256 * 1024));
                if last_pct.swap(bucket, Ordering::Relaxed) != bucket {
                    let _ = tx.send(EngineEvent::UpdateProgress { downloaded, total });
                    core.notify_ui();
                }
            })
            .await;

            match res {
                Ok(installer_path) => {
                    if let Err(err) = updater::launch_installer_script(&installer_path) {
                        let _ = core.event_tx.send(EngineEvent::UpdateError(err));
                    } else {
                        let _ = core.event_tx.send(EngineEvent::UpdateReady(installer_path));
                    }
                }
                Err(err) => {
                    let _ = core.event_tx.send(EngineEvent::UpdateError(err));
                }
            }
            core.notify_ui();
        });
    }

    pub fn parse_hotkey(spec: &str) -> Result<HotKey, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("Hotkey cannot be empty".to_string());
        }

        let parts: Vec<&str> = trimmed
            .split('+')
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect();
        if parts.is_empty() {
            return Err(format!("Invalid hotkey '{trimmed}'"));
        }

        let mut mods = Modifiers::empty();
        let mut key_code: Option<Code> = None;

        for (idx, part) in parts.iter().enumerate() {
            let is_last = idx + 1 == parts.len();
            if !is_last {
                match part.to_ascii_lowercase().as_str() {
                    "alt" | "option" => mods |= Modifiers::ALT,
                    "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => {
                        mods |= Modifiers::CONTROL
                    }
                    "shift" => mods |= Modifiers::SHIFT,
                    "super" | "win" | "windows" | "meta" | "cmd" | "command" => {
                        mods |= Modifiers::SUPER
                    }
                    other => return Err(format!("Unknown hotkey modifier '{other}' in '{trimmed}'")),
                }
            } else {
                key_code = Some(parse_key_code(part).ok_or_else(|| {
                    format!("Unknown hotkey key '{part}' in '{trimmed}'")
                })?);
            }
        }

        let code = key_code.ok_or_else(|| format!("Missing key in hotkey '{trimmed}'"))?;
        let mods_opt = if mods.is_empty() { None } else { Some(mods) };
        Ok(HotKey::new(mods_opt, code))
    }
}

fn parse_key_code(key: &str) -> Option<Code> {
    match key.trim().to_ascii_lowercase().as_str() {
        "a" | "keya" => Some(Code::KeyA),
        "b" | "keyb" => Some(Code::KeyB),
        "c" | "keyc" => Some(Code::KeyC),
        "d" | "keyd" => Some(Code::KeyD),
        "e" | "keye" => Some(Code::KeyE),
        "f" | "keyf" => Some(Code::KeyF),
        "g" | "keyg" => Some(Code::KeyG),
        "h" | "keyh" => Some(Code::KeyH),
        "i" | "keyi" => Some(Code::KeyI),
        "j" | "keyj" => Some(Code::KeyJ),
        "k" | "keyk" => Some(Code::KeyK),
        "l" | "keyl" => Some(Code::KeyL),
        "m" | "keym" => Some(Code::KeyM),
        "n" | "keyn" => Some(Code::KeyN),
        "o" | "keyo" => Some(Code::KeyO),
        "p" | "keyp" => Some(Code::KeyP),
        "q" | "keyq" => Some(Code::KeyQ),
        "r" | "keyr" => Some(Code::KeyR),
        "s" | "keys" => Some(Code::KeyS),
        "t" | "keyt" => Some(Code::KeyT),
        "u" | "keyu" => Some(Code::KeyU),
        "v" | "keyv" => Some(Code::KeyV),
        "w" | "keyw" => Some(Code::KeyW),
        "x" | "keyx" => Some(Code::KeyX),
        "y" | "keyy" => Some(Code::KeyY),
        "z" | "keyz" => Some(Code::KeyZ),
        "0" | "digit0" => Some(Code::Digit0),
        "1" | "digit1" => Some(Code::Digit1),
        "2" | "digit2" => Some(Code::Digit2),
        "3" | "digit3" => Some(Code::Digit3),
        "4" | "digit4" => Some(Code::Digit4),
        "5" | "digit5" => Some(Code::Digit5),
        "6" | "digit6" => Some(Code::Digit6),
        "7" | "digit7" => Some(Code::Digit7),
        "8" | "digit8" => Some(Code::Digit8),
        "9" | "digit9" => Some(Code::Digit9),
        "f1" => Some(Code::F1),
        "f2" => Some(Code::F2),
        "f3" => Some(Code::F3),
        "f4" => Some(Code::F4),
        "f5" => Some(Code::F5),
        "f6" => Some(Code::F6),
        "f7" => Some(Code::F7),
        "f8" => Some(Code::F8),
        "f9" => Some(Code::F9),
        "f10" => Some(Code::F10),
        "f11" => Some(Code::F11),
        "f12" => Some(Code::F12),
        "f13" => Some(Code::F13),
        "f14" => Some(Code::F14),
        "f15" => Some(Code::F15),
        "f16" => Some(Code::F16),
        "f17" => Some(Code::F17),
        "f18" => Some(Code::F18),
        "f19" => Some(Code::F19),
        "f20" => Some(Code::F20),
        "f21" => Some(Code::F21),
        "f22" => Some(Code::F22),
        "f23" => Some(Code::F23),
        "f24" => Some(Code::F24),
        "space" => Some(Code::Space),
        "enter" | "return" => Some(Code::Enter),
        "tab" => Some(Code::Tab),
        "backspace" => Some(Code::Backspace),
        "escape" | "esc" => Some(Code::Escape),
        "delete" | "del" => Some(Code::Delete),
        "insert" | "ins" => Some(Code::Insert),
        "home" => Some(Code::Home),
        "end" => Some(Code::End),
        "pageup" | "pgup" => Some(Code::PageUp),
        "pagedown" | "pgdn" => Some(Code::PageDown),
        "up" | "arrowup" => Some(Code::ArrowUp),
        "down" | "arrowdown" => Some(Code::ArrowDown),
        "left" | "arrowleft" => Some(Code::ArrowLeft),
        "right" | "arrowright" => Some(Code::ArrowRight),
        "comma" | "," => Some(Code::Comma),
        "period" | "." => Some(Code::Period),
        "slash" | "/" => Some(Code::Slash),
        "backslash" | "\\" => Some(Code::Backslash),
        "semicolon" | ";" => Some(Code::Semicolon),
        "quote" | "'" => Some(Code::Quote),
        "bracketleft" | "[" => Some(Code::BracketLeft),
        "bracketright" | "]" => Some(Code::BracketRight),
        "minus" | "-" => Some(Code::Minus),
        "equal" | "=" => Some(Code::Equal),
        "backquote" | "`" => Some(Code::Backquote),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hotkey_supports_modifiers_and_presets() {
        assert!(DictationEngine::parse_hotkey("Alt+Space").is_ok());
        assert!(DictationEngine::parse_hotkey("CommandOrControl+Space").is_ok());
        assert!(DictationEngine::parse_hotkey("Ctrl+Shift+F9").is_ok());
        assert!(DictationEngine::parse_hotkey("").is_err());
        assert!(DictationEngine::parse_hotkey("Bogus+Space").is_err());
        assert!(DictationEngine::parse_hotkey("Alt+NotAKey").is_err());
    }
}
