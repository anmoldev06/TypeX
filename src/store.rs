use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub groq_api_key: String,
    #[serde(default = "default_whisper_model")]
    pub whisper_model: String,
    #[serde(default = "default_llm_model")]
    pub llm_model: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_enabled_languages")]
    pub enabled_languages: Vec<String>,
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_hotkey_mode")]
    pub hotkey_mode: String,
    #[serde(default = "default_true")]
    pub auto_paste: bool,
    #[serde(default = "default_true")]
    pub copy_to_clipboard: bool,
    #[serde(default)]
    pub restore_clipboard: bool,
    #[serde(default)]
    pub bypass_cleanup: bool,
    #[serde(default = "default_cleanup_system_prompt")]
    pub cleanup_system_prompt: String,
    #[serde(default)]
    pub input_device: String,
    #[serde(default = "default_true")]
    pub trim_silence: bool,
    #[serde(default)]
    pub mute_media_while_listening: bool,
    #[serde(default)]
    pub launch_on_startup: bool,
}

fn default_whisper_model() -> String {
    "whisper-large-v3-turbo".to_string()
}

fn default_llm_model() -> String {
    "llama-3.1-8b-instant".to_string()
}

fn default_language() -> String {
    "auto".to_string()
}

fn default_enabled_languages() -> Vec<String> {
    vec![
        "en".to_string(),
        "en-IN".to_string(),
        "hi".to_string(),
    ]
}

fn default_hotkey() -> String {
    "Alt+Space".to_string()
}

fn default_hotkey_mode() -> String {
    "toggle".to_string()
}

fn default_true() -> bool {
    true
}

fn default_cleanup_system_prompt() -> String {
    crate::groq::default_cleanup_base_prompt()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            groq_api_key: String::new(),
            whisper_model: default_whisper_model(),
            llm_model: default_llm_model(),
            language: default_language(),
            enabled_languages: default_enabled_languages(),
            hotkey: default_hotkey(),
            hotkey_mode: default_hotkey_mode(),
            auto_paste: true,
            copy_to_clipboard: true,
            restore_clipboard: false,
            bypass_cleanup: false,
            cleanup_system_prompt: default_cleanup_system_prompt(),
            input_device: String::new(),
            trim_silence: true,
            mute_media_while_listening: false,
            launch_on_startup: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub trigger: String,
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalRules {
    #[serde(default = "default_true")]
    pub remove_fillers: bool,
    #[serde(default = "default_true")]
    pub fix_self_corrections: bool,
    #[serde(default = "default_true")]
    pub auto_format_lists: bool,
    #[serde(default)]
    pub custom_prompt: String,
}

impl Default for GlobalRules {
    fn default() -> Self {
        Self {
            remove_fillers: true,
            fix_self_corrections: true,
            auto_format_lists: true,
            custom_prompt: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRule {
    pub id: String,
    pub process_name: String,
    pub app_label: String,
    pub instructions: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub raw_text: String,
    pub cleaned_text: String,
    pub target_app: String,
    pub duration_ms: u64,
    pub whisper_model: String,
    pub llm_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePayload {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub dictionary: Vec<String>,
    #[serde(default)]
    pub snippets: Vec<Snippet>,
    #[serde(default)]
    pub global_rules: GlobalRules,
    #[serde(default)]
    pub app_rules: Vec<AppRule>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
}

pub struct AppStore {
    pub data: Mutex<AppStatePayload>,
    path: PathBuf,
}

impl AppStore {
    pub fn load() -> Self {
        let base = dirs::config_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("TypeX");
        let path = dir.join("state.json");

        let payload = if path.exists() {
            match fs::read_to_string(&path) {
                Ok(raw) => serde_json::from_str::<AppStatePayload>(&raw).unwrap_or_default(),
                Err(_) => AppStatePayload::default(),
            }
        } else {
            AppStatePayload::default()
        };

        Self {
            data: Mutex::new(payload),
            path,
        }
    }

    pub fn save_payload(&self, payload: &AppStatePayload) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {e}"))?;
        }
        let json = serde_json::to_string_pretty(payload)
            .map_err(|e| format!("Failed to serialize state: {e}"))?;
        let tmp_path = self.path.with_extension("json.tmp");
        fs::write(&tmp_path, &json)
            .map_err(|e| format!("Failed to write state file: {e}"))?;
        if self.path.exists() {
            let _ = fs::remove_file(&self.path);
        }
        fs::rename(&tmp_path, &self.path)
            .map_err(|e| format!("Failed to commit state file: {e}"))?;
        Ok(())
    }

    pub fn export_backup(&self, dest: &std::path::Path) -> Result<(), String> {
        let data = self
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        let json = serde_json::to_string_pretty(&*data)
            .map_err(|e| format!("Failed to serialize backup: {e}"))?;
        fs::write(dest, json).map_err(|e| format!("Failed to write backup file: {e}"))
    }

    pub fn import_backup(&self, src: &std::path::Path) -> Result<AppStatePayload, String> {
        let raw = fs::read_to_string(src).map_err(|e| format!("Failed to read backup file: {e}"))?;
        let parsed: AppStatePayload =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid TypeX backup JSON: {e}"))?;
        self.save_payload(&parsed)?;
        let mut data = self
            .data
            .lock()
            .map_err(|_| "Store lock poisoned".to_string())?;
        *data = parsed.clone();
        Ok(parsed)
    }
}
