use std::path::{Path, PathBuf};

use etcetera::app_strategy::{choose_app_strategy, AppStrategy, AppStrategyArgs};
use serde::{Deserialize, Serialize};

/// Application configuration, persisted across runs as TOML.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    dump_folder: Option<PathBuf>,

    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Config {
    /// Loads the persisted configuration, if any.
    pub fn load() -> Self {
        Self::load_from(Self::default_path())
    }

    /// Returns the folder to open dump file dialogs in, if it still exists.
    pub fn dump_folder(&self) -> Option<&Path> {
        self.dump_folder.as_deref().filter(|folder| folder.is_dir())
    }

    /// Remembers `folder` and persists the configuration, logging failures.
    pub fn set_dump_folder(&mut self, folder: &Path) {
        self.dump_folder = Some(folder.to_path_buf());

        if let Err(err) = self.save() {
            log::error!("Couldn't persist config: {err}");
        }
    }

    /// Remembers the folder containing `file` as the dump file dialog folder.
    pub fn set_dump_folder_from_file(&mut self, file: &Path) {
        if let Some(folder) = file.parent() {
            self.set_dump_folder(folder);
        }
    }

    fn default_path() -> Option<PathBuf> {
        let strategy = choose_app_strategy(AppStrategyArgs {
            top_level_domain: "org".to_string(),
            author: "fengalin".to_string(),
            app_name: "jstation-controller".to_string(),
        })
        .ok()?;

        Some(strategy.config_dir().join("config.toml"))
    }

    fn load_from(file: Option<PathBuf>) -> Self {
        let content = file
            .as_ref()
            .and_then(|file| std::fs::read_to_string(file).ok());
        let mut config: Config = content
            .and_then(|content| match toml::from_str(&content) {
                Ok(config) => Some(config),
                Err(err) => {
                    log::error!("Couldn't parse config file: {err}");
                    None
                }
            })
            .unwrap_or_default();
        config.file = file;

        config
    }

    fn save(&self) -> std::io::Result<()> {
        let file = self
            .file
            .as_ref()
            .ok_or_else(|| std::io::Error::other("no config directory"))?;
        let parent = file
            .parent()
            .ok_or_else(|| std::io::Error::other("config file has no parent"))?;
        let content = toml::to_string(self).map_err(std::io::Error::other)?;

        std::fs::create_dir_all(parent)?;
        std::fs::write(file, content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_file(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "jstation-controller-{}-{test}/config/config.toml",
            std::process::id()
        ))
    }

    fn remove_temp_config(file: &Path) {
        let dir = file
            .parent()
            .and_then(Path::parent)
            .expect("temp config dir");

        if dir.exists() {
            std::fs::remove_dir_all(dir).expect("remove temp config dir");
        }
    }

    fn write_config(file: &Path, content: &str) {
        std::fs::create_dir_all(file.parent().expect("config dir")).expect("create config dir");
        std::fs::write(file, content).expect("write config file");
    }

    #[test]
    fn load_returns_default_without_file() {
        let file = temp_config_file("missing");
        let config = Config::load_from(Some(file.clone()));

        assert!(config.dump_folder().is_none());

        remove_temp_config(&file);
    }

    #[test]
    fn load_returns_default_for_empty_file() {
        let file = temp_config_file("empty");
        write_config(&file, "");

        let config = Config::load_from(Some(file.clone()));

        assert!(config.dump_folder().is_none());

        remove_temp_config(&file);
    }

    #[test]
    fn load_ignores_invalid_toml() {
        let file = temp_config_file("invalid");
        write_config(&file, "not [valid toml");

        let config = Config::load_from(Some(file.clone()));

        assert!(config.dump_folder().is_none());

        remove_temp_config(&file);
    }

    #[test]
    fn set_persists_and_load_reads_back() {
        let file = temp_config_file("roundtrip");
        let mut config = Config::load_from(Some(file.clone()));
        let temp_dir = std::env::temp_dir();

        config.set_dump_folder(&temp_dir);

        let loaded = Config::load_from(Some(file.clone()));
        assert_eq!(loaded.dump_folder(), Some(temp_dir.as_path()));

        remove_temp_config(&file);
    }

    #[test]
    fn load_ignores_unknown_keys() {
        let file = temp_config_file("unknown");
        let mut config = Config::load_from(Some(file.clone()));
        let temp_dir = std::env::temp_dir();
        config.set_dump_folder(&temp_dir);

        let content = std::fs::read_to_string(&file).expect("read config file");
        std::fs::write(&file, format!("{content}unknown_key = 1\n")).expect("write config file");

        let loaded = Config::load_from(Some(file.clone()));
        assert_eq!(loaded.dump_folder(), Some(temp_dir.as_path()));

        remove_temp_config(&file);
    }

    #[test]
    fn dump_folder_returns_none_when_folder_is_missing() {
        let file = temp_config_file("stale");
        let mut config = Config::load_from(Some(file.clone()));
        let missing = std::env::temp_dir().join(format!(
            "nonexistent-jstation-controller-{}",
            std::process::id()
        ));

        config.set_dump_folder(&missing);

        assert!(config.dump_folder().is_none());

        remove_temp_config(&file);
    }

    #[test]
    fn set_dump_folder_from_file_remembers_parent() {
        let file = temp_config_file("parent");
        let mut config = Config::load_from(Some(file.clone()));
        let temp_dir = std::env::temp_dir();

        config.set_dump_folder_from_file(&temp_dir.join("file.syx"));

        assert_eq!(config.dump_folder(), Some(temp_dir.as_path()));

        remove_temp_config(&file);
    }
}
