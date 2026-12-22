//! Settings, first steps and licenses (PRD 4.8, S1, S12).

use potoa_core::{AppError, AppResult, ErrorCode};
use potoa_store::{backup, settings};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Context, Engine};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub faces_enabled: bool,
    /// `None`: finished or left for good.
    pub setup_step: Option<SetupStep>,
    /// Notices the user closed.
    pub dismissed: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            faces_enabled: true,
            setup_step: Some(SetupStep::Folder),
            dismissed: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SetupStep {
    Folder,
    Models,
    Tags,
    Trial,
    Apply,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct License {
    pub name: String,
    pub version: String,
    pub license: String,
    pub text: String,
}

const SETTINGS: &str = "settings";

impl Context {
    pub(crate) fn settings(&self) -> AppResult<Settings> {
        let stored = self.store.read(|db| settings::get(db, SETTINGS))?;
        Ok(stored.unwrap_or_default())
    }
}

impl Engine {
    pub fn get_settings(&self) -> AppResult<Settings> {
        self.context.settings()
    }

    /// Switching faces off ends the search for them. What was found stays.
    pub fn update_settings(&self, settings: Settings) -> AppResult<()> {
        self.context
            .store
            .write(|db| settings::set(db, SETTINGS, &settings))?;
        if !settings.faces_enabled {
            self.stop_faces()?;
        }
        Ok(())
    }

    /// Programs, models, data and libraries.
    pub fn list_licenses(&self) -> AppResult<Vec<License>> {
        let LicenseFile { texts, packages } = serde_json::from_str(include_str!("licenses.json"))
            .map_err(|_| AppError::new(ErrorCode::Internal, "licenses.json"))?;
        let text = |index: usize| texts.get(index).cloned().unwrap_or_default();
        let find = |name: &str| packages.iter().find(|package| package.name == name);
        let assets = self.context.ports.assets.list().into_iter().map(|asset| License {
            text: find(&asset.name)
                .map(|known| text(known.text))
                .unwrap_or(asset.source),
            name: asset.name,
            version: asset.version,
            license: asset.license,
        });
        let libraries = packages.iter().filter(|package| !package.version.is_empty());
        let libraries = libraries.map(|package| License {
            name: package.name.clone(),
            version: package.version.clone(),
            license: package.license.clone(),
            text: text(package.text),
        });
        Ok(assets.chain(libraries).collect())
    }

    /// Copies the database when the last copy is older than a day (PRD SET-6). Called at
    /// the start of the app; takes seconds.
    pub fn back_up(&self) -> AppResult<()> {
        backup::make_if_due(&self.context.store)
    }
}

/// Made by `tools/update-licenses.mjs`. Many packages share a text.
#[derive(Deserialize)]
struct LicenseFile {
    texts: Vec<String>,
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    /// Empty for the programs and models in `assets.json`, which know their own.
    version: String,
    license: String,
    /// Index in `texts`.
    text: usize,
}
