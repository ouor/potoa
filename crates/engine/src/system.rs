//! Settings, first steps and licenses (PRD 4.8, S1, S12).

use potoa_core::{AppError, AppResult, ErrorCode};
use potoa_store::{
    StoreResult, Transaction, backup,
    settings::{self, Stored},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Context, Engine};

/// Also stored. A new field needs `#[serde(default)]`, or the settings of older versions can
/// no longer be read; a test keeps their form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    /// Whether to look for faces. `None`: not asked yet, and so nothing starts. Only
    /// `set_faces_enabled` changes it.
    pub faces_enabled: Option<bool>,
    /// `None`: finished or left for good.
    pub setup_step: Option<SetupStep>,
    /// Notices the user closed.
    pub dismissed: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            faces_enabled: None,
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
        Ok(self.store.read(read)?)
    }

    /// The one answer to whether faces may be looked for (PRD PPL-10).
    pub(crate) fn may_look_for_faces(&self) -> AppResult<bool> {
        Ok(self.settings()?.faces_enabled == Some(true))
    }
}

fn read(db: &Transaction<'_>) -> StoreResult<Settings> {
    Ok(match settings::get(db, SETTINGS)? {
        Stored::Value(settings) => settings,
        Stored::Nothing => Settings::default(),
        // Nothing starts that the user may have refused, and the setup does not come back.
        Stored::Unreadable => {
            tracing::warn!("the settings are unreadable");
            Settings {
                faces_enabled: Some(false),
                setup_step: None,
                ..Settings::default()
            }
        }
    })
}

/// Unless they are switched off.
pub(crate) fn ask_about_faces_again(db: &Transaction<'_>) -> StoreResult<()> {
    match read(db)?.faces_enabled {
        Some(false) => Ok(()),
        _ => put_faces_enabled(db, None),
    }
}

fn put_faces_enabled(db: &Transaction<'_>, enabled: Option<bool>) -> StoreResult<()> {
    let settings = Settings {
        faces_enabled: enabled,
        ..read(db)?
    };
    settings::set(db, SETTINGS, &settings)
}

impl Engine {
    pub fn get_settings(&self) -> AppResult<Settings> {
        self.context.settings()
    }

    /// All but `faces_enabled`: a window that has not read the settings again would bring
    /// back an old answer.
    pub fn update_settings(&self, mut settings: Settings) -> AppResult<()> {
        Ok(self.context.store.write(|db| {
            settings.faces_enabled = read(db)?.faces_enabled;
            settings::set(db, SETTINGS, &settings)
        })?)
    }

    /// The answer of the user, and the only way to give it. "Yes" starts nothing by itself:
    /// see [`Engine::start_faces`]. "No" ends the search. What was found stays.
    pub fn set_faces_enabled(&self, enabled: bool) -> AppResult<()> {
        self.context
            .store
            .write(|db| put_faces_enabled(db, Some(enabled)))?;
        if !enabled {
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

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use potoa_core::search::SearchQuery;
    use serde::{Serialize, de::DeserializeOwned};

    use super::Settings;
    use crate::{jobs::plan::Scope, tags::UnfinishedTag};

    fn stays_readable<T: Serialize + DeserializeOwned + Debug>(stored: &str) {
        let value: T = serde_json::from_str(stored).unwrap();
        assert_eq!(serde_json::to_string(&value).unwrap(), stored);
    }

    /// Never edit these texts. When a type gets a field with a default, its text no longer
    /// comes out the same: then add a new text, and for the old one only check that it is read.
    #[test]
    fn what_older_versions_stored_stays_readable() {
        stays_readable::<SearchQuery>(
            r#"{"people":[1],"values":[{"tag":2,"value":3}],"dates":[{"type":"range","from":"2023","to":"2023-05"},{"type":"monthUnknown","year":2022},{"type":"unknown"}],"dateSources":["human","fileName"],"places":[4],"accounts":["a"],"unsure":"include"}"#,
        );
        stays_readable::<Settings>(
            r#"{"theme":"dark","facesEnabled":false,"setupStep":"trial","dismissed":["a"]}"#,
        );
        stays_readable::<Settings>(
            r#"{"theme":"system","facesEnabled":null,"setupStep":null,"dismissed":[]}"#,
        );
        stays_readable::<UnfinishedTag>(
            r#"{"request":"컵","definition":{"name":"컵","kind":"yesNo","scope":"everything","question":"컵?","values":[{"label":"컵","criterion":"a cup"}]}}"#,
        );
        stays_readable::<Scope>(
            r#"{"questions":{"type":"tag","tag":1,"revision":2},"fixed":true,"search":null}"#,
        );
    }
}
