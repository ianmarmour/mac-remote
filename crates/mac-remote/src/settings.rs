//! What the application remembers between launches.

use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
};

use companion::{Credentials, DeviceName};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Lets only the owner read and change the file, because it holds private keys.
const FILE_MODE: u32 = 0o600;
/// Lets only the owner list and change the directory.
const DIRECTORY_MODE: u32 = 0o700;
/// The extension of a file that is not complete yet.
const PARTIAL_EXTENSION: &str = "partial";
/// The extension of a file that could not be understood.
const INVALID_EXTENSION: &str = "invalid";

/// Why the settings could not be loaded or saved. The messages are written for the user.
#[derive(Debug, Error)]
pub enum SettingsError {
    /// The file system refused.
    #[error("the settings can't be stored: {0}")]
    Storage(#[from] io::Error),
    /// The file has the wrong format.
    #[error("the settings are damaged, so every Apple TV must be paired again: {0}")]
    Format(#[from] serde_json::Error),
}

/// The paired Apple TVs, and what the user decided.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The Apple TV to connect to on launch.
    pub last_device: Option<DeviceName>,
    /// Whether the user decided if the application opens at login.
    pub login_decided: bool,
    /// The credentials of each paired Apple TV.
    pub devices: BTreeMap<DeviceName, Credentials>,
}

/// The file that holds the settings.
#[derive(Debug, Clone)]
pub struct SettingsFile {
    /// Where the file is.
    path: PathBuf,
}

impl SettingsFile {
    /// Refers to a file, which does not have to exist.
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Reads the settings, which are empty if there is no file. A damaged file is renamed, so that
    /// saving does not overwrite it.
    pub fn load(&self) -> Result<Settings, SettingsError> {
        let content = match fs::read(&self.path) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Settings::default()),
            Err(error) => return Err(error.into()),
        };
        let settings = serde_json::from_slice(&content);
        if settings.is_err() {
            fs::rename(&self.path, self.path.with_extension(INVALID_EXTENSION))?;
        }
        Ok(settings?)
    }

    /// Replaces the settings. A crash leaves either the old or the new ones.
    pub fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        if let Some(directory) = self.path.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(DIRECTORY_MODE)
                .create(directory)?;
        }
        let partial = self.path.with_extension(PARTIAL_EXTENSION);
        // An earlier crash can leave a partial file behind.
        match fs::remove_file(&partial) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(&partial)?;
        file.write_all(&serde_json::to_vec_pretty(settings)?)?;
        file.sync_all()?;
        fs::rename(&partial, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use tempfile::{TempDir, tempdir};

    use super::*;

    /// Returns a settings file in a directory that does not exist yet.
    fn file(parent: &TempDir) -> SettingsFile {
        SettingsFile::new(parent.path().join("Mac Remote/settings.json"))
    }

    /// Returns settings with one paired device.
    fn settings() -> Settings {
        let key = "ab".repeat(32);
        let credentials = serde_json::json!({
            "device_id": "device",
            "device_public_key": key,
            "client_id": "client",
            "client_secret_key": key,
        });
        Settings {
            last_device: Some("Living Room".into()),
            login_decided: true,
            devices: BTreeMap::from([(
                "Living Room".into(),
                serde_json::from_value(credentials).unwrap(),
            )]),
        }
    }

    #[test]
    fn settings_survive_a_restart() {
        let directory = tempdir().unwrap();
        let file = file(&directory);
        assert_eq!(file.load().unwrap(), Settings::default());
        file.save(&Settings::default()).unwrap();
        file.save(&settings()).unwrap();
        assert_eq!(file.load().unwrap(), settings());
    }

    #[test]
    fn only_the_owner_can_read_the_settings() {
        let directory = tempdir().unwrap();
        let file = file(&directory);
        file.save(&settings()).unwrap();
        let mode = fs::metadata(&file.path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, FILE_MODE);
    }

    #[test]
    fn damaged_settings_are_kept() {
        let directory = tempdir().unwrap();
        let file = file(&directory);
        file.save(&settings()).unwrap();
        fs::write(&file.path, "{").unwrap();
        assert!(matches!(file.load(), Err(SettingsError::Format(_))));
        let kept = file.path.with_extension(INVALID_EXTENSION);
        assert_eq!(fs::read_to_string(kept).unwrap(), "{");
        assert_eq!(file.load().unwrap(), Settings::default());
    }
}
