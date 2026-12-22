//! Settings, first steps and licenses (PRD 4.8, S1, S12).

use potoa_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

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

impl Engine {
    pub fn get_settings(&self) -> AppResult<Settings> {
        Err(AppError::not_implemented("system.get_settings"))
    }

    pub fn update_settings(&self, _settings: Settings) -> AppResult<()> {
        Err(AppError::not_implemented("system.update_settings"))
    }

    /// Programs, models, data and libraries.
    pub fn list_licenses(&self) -> AppResult<Vec<License>> {
        Err(AppError::not_implemented("system.list_licenses"))
    }
}
