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
    pub launch_on_startup: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub auto_update_on_launch: bool,
    #[serde(default = "default_true")]
    pub text_fix_enabled: bool,
    #[serde(default = "default_fix_hotkey_hinglish")]
    pub fix_hotkey_hinglish: String,
    #[serde(default = "default_fix_hotkey_hindi")]
    pub fix_hotkey_hindi: String,
    #[serde(default = "default_fix_hotkey_english")]
    pub fix_hotkey_english: String,
    #[serde(default = "default_fix_prompt")]
    pub fix_prompt: String,
}

fn default_whisper_model() -> String {
    "whisper-large-v3-turbo".to_string()
}

fn default_llm_model() -> String {
    "qwen/qwen3.8-27b".to_string()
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

fn default_fix_hotkey_hinglish() -> String {
    "CommandOrControl+Shift+S".to_string()
}

fn default_fix_hotkey_hindi() -> String {
    "CommandOrControl+Shift+H".to_string()
}

fn default_fix_hotkey_english() -> String {
    "CommandOrControl+Shift+E".to_string()
}

fn default_fix_prompt() -> String {
    crate::groq::default_simplify_prompt()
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
            launch_on_startup: false,
            auto_check_updates: true,
            auto_update_on_launch: false,
            text_fix_enabled: true,
            fix_hotkey_hinglish: default_fix_hotkey_hinglish(),
            fix_hotkey_hindi: default_fix_hotkey_hindi(),
            fix_hotkey_english: default_fix_hotkey_english(),
            fix_prompt: default_fix_prompt(),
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

fn default_schema_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatePayload {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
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

impl Default for AppStatePayload {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            settings: Settings::default(),
            dictionary: Vec::new(),
            snippets: Vec::new(),
            global_rules: GlobalRules::default(),
            app_rules: Vec::new(),
            history: Vec::new(),
        }
    }
}

pub struct AppStore {
    pub data: Mutex<AppStatePayload>,
    path: PathBuf,
}

impl AppStore {
    pub fn default_state_path() -> PathBuf {
        let base = dirs::config_dir()
            .or_else(dirs::data_local_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("TypeX").join("state.json")
    }

    pub fn load() -> Self {
        Self::load_from_path(Self::default_state_path())
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        let payload = if path.exists() {
            match fs::read_to_string(&path) {
                Ok(raw) => match serde_json::from_str::<AppStatePayload>(&raw) {
                    Ok(parsed) => parsed,
                    Err(_) => {
                        backup_corrupt_file(&path);
                        AppStatePayload::default()
                    }
                },
                Err(_) => {
                    backup_corrupt_file(&path);
                    AppStatePayload::default()
                }
            }
        } else {
            AppStatePayload::default()
        };

        Self {
            data: Mutex::new(payload),
            path,
        }
    }

    pub fn state_path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn backup_before_update(&self) -> Result<Option<PathBuf>, String> {
        if !self.path.exists() {
            return Ok(None);
        }
        let bak_path = self.path.with_extension("json.pre-update.bak");
        let prev_bak_path = self.path.with_extension("json.pre-update.prev.bak");
        if bak_path.exists() {
            let _ = fs::copy(&bak_path, &prev_bak_path);
        }
        fs::copy(&self.path, &bak_path)
            .map_err(|e| format!("Failed to back up state before update: {e}"))?;
        Ok(Some(bak_path))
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

fn backup_corrupt_file(path: &std::path::Path) {
    let ts = chrono::Utc::now().timestamp();
    let backup = path.with_extension(format!("json.corrupt.{ts}.bak"));
    let _ = fs::copy(path, backup);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_state_is_backed_up_before_defaulting() {
        let dir = std::env::temp_dir().join(format!(
            "typex_store_test_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(1)
        ));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("state.json");
        fs::write(&path, "{ invalid json !!!").unwrap();

        let store = AppStore::load_from_path(path.clone());
        let data = store.data.lock().unwrap();
        assert_eq!(data.schema_version, 1);
        drop(data);

        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("state.json.corrupt.")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        let bak_content = fs::read_to_string(backups[0].path()).unwrap();
        assert_eq!(bak_content, "{ invalid json !!!");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_before_update_creates_and_rotates_backup() {
        let dir = std::env::temp_dir().join(format!(
            "typex_update_bak_test_{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(2)
        ));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("state.json");
        let store = AppStore::load_from_path(path.clone());

        let mut p = AppStatePayload::default();
        p.dictionary.push("first".to_string());
        store.save_payload(&p).unwrap();
        let b1 = store.backup_before_update().unwrap().unwrap();
        assert!(b1.exists());
        assert!(fs::read_to_string(&b1).unwrap().contains("first"));

        p.dictionary.push("second".to_string());
        store.save_payload(&p).unwrap();
        let b2 = store.backup_before_update().unwrap().unwrap();
        assert!(fs::read_to_string(&b2).unwrap().contains("second"));
        let prev = path.with_extension("json.pre-update.prev.bak");
        assert!(prev.exists());
        assert!(fs::read_to_string(&prev).unwrap().contains("first"));

        let _ = fs::remove_dir_all(&dir);
    }
}
