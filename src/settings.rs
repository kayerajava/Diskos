//! What Diskos remembers between two starts.

use std::path::PathBuf;

use serde_json::{Value, json};

/// `%APPDATA%\Diskos`, or `DISKOS_HOME` for tests.
fn file() -> Option<PathBuf> {
    let dir = match std::env::var_os("DISKOS_HOME") {
        Some(home) => home.into(),
        None => PathBuf::from(std::env::var_os("APPDATA")?).join("Diskos"),
    };
    Some(dir.join("settings.json"))
}

pub struct Settings(Value);

impl Settings {
    pub fn load() -> Self {
        let text = file().and_then(|f| std::fs::read_to_string(f).ok());
        Self(text.and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or(json!({})))
    }

    fn set(&mut self, name: &str, value: Value) {
        self.0[name] = value;
        if let Some(file) = file() {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, format!("{:#}", self.0));
        }
    }

    /// Nothing to follow Windows.
    pub fn dark(&self) -> Option<bool> {
        self.0["dark"].as_bool()
    }

    pub fn set_dark(&mut self, dark: Option<bool>) {
        self.set("dark", json!(dark));
    }

    /// Whether the user may move things to the Recycle Bin from here. Off until they turn it on.
    pub fn recycle(&self) -> bool {
        self.0["recycle"].as_bool().unwrap_or(false)
    }

    pub fn set_recycle(&mut self, on: bool) {
        self.set("recycle", json!(on));
    }
}
