//! The commands the UI can call. Each one forwards to the engine on a worker thread.

use std::path::{Path, PathBuf};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    criteria::TagDefinition,
    date::PartialDate,
    ids::{
        ChangeId, CopyPreviewId, CopyRunId, FaceId, FileId, FolderId, JobId, PersonId, PhotoId,
        SavePreviewId, SaveRunId, TagId, ValueId,
    },
    ports::AssetId,
    save::SaveOptions,
    search::SearchQuery,
    tag::Strictness,
};
use potoa_engine::{
    Change, Event,
    copy::{CopyPreview, CopyRun, CopyTarget},
    jobs::{JobsOverview, ResumeMode},
    library::{EditQuestion, Folder, LibrarySummary, PairAnswer, ProblemFile},
    models::Model,
    people::{
        FaceQuestion, FaceTarget, Group, GroupDetail, NameOutcome, PairQuestion, PeopleOverview, SeenGroup,
    },
    photos::{DateSelection, PhotoDetail},
    review::{ReviewGroup, ReviewList, ReviewOutcome, ReviewPage, ReviewSubmission},
    save::{InterruptedChoice, SavePreview, SaveRun, SaveTarget},
    search::{QueryLabels, Relaxation, SearchResult, Suggestions},
    system::{License, Settings},
    tags::{
        ApplyEstimate, ApplyTarget, DraftOutcome, GuessAnswer, StrictnessPreview, Tag, TagQuestion,
        UnfinishedTag,
    },
    trial::{TrialOverview, TrialResult},
};
use potoa_store::backup::{self, Backup};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State, Wry};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

use crate::backend::{Backend, dev_photos};

/// The one event of the app, see [`Event`].
#[derive(Debug, Clone, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct AppEvent(pub Event);

/// Commands with the same name and arguments as an engine method.
macro_rules! commands {
    ($($name:ident($($argument:ident: $type:ty),*) -> $result:ty;)*) => {
        $(
            #[tauri::command]
            async fn $name(backend: State<'_, Backend>, $($argument: $type),*) -> AppResult<$result> {
                let engine = backend.engine()?;
                blocking(move || engine.$name($($argument),*)).await
            }
        )*

        pub fn api() -> Builder<Wry> {
            Builder::new()
                .error_handling(ErrorHandlingMode::Result)
                // One type per struct, not one for each direction.
                .disable_serde_phases()
                .commands(collect_commands![
                    $($name,)*
                    choose_folder, choose_copy_place, choose_model_file, get_app_version, list_backups, restore_backup,
                    start_new_library, open_log_folder, quit
                ])
                .events(collect_events![AppEvent])
        }
    };
}

commands! {
    // jobs
    get_jobs() -> JobsOverview;
    pause_job(job: JobId) -> ();
    resume_job(job: JobId, mode: ResumeMode) -> ();
    cancel_job(job: JobId) -> ();
    start_faces() -> JobId;
    set_faces_enabled(enabled: bool) -> ();
    start_new_photos() -> JobId;

    // library
    list_folders() -> Vec<Folder>;
    remove_folder(folder: FolderId) -> ();
    rescan() -> ();
    get_library_summary() -> LibrarySummary;
    list_problem_files() -> Vec<ProblemFile>;
    retry_problem_files(paths: Vec<String>) -> ();
    list_edit_questions() -> Vec<EditQuestion>;
    answer_edit_question(question: EditQuestion, answer: PairAnswer) -> ();
    show_in_explorer(file: FileId) -> ();
    show_problem_file(path: String) -> ();

    // search
    search_photos(query: SearchQuery) -> SearchResult;
    suggest(text: String, query: SearchQuery) -> Suggestions;
    relax_query(query: SearchQuery) -> Vec<Relaxation>;
    describe_query(query: SearchQuery) -> QueryLabels;

    // photos
    get_photo(photo: PhotoId) -> PhotoDetail;
    set_tag_value(photos: Vec<PhotoId>, tag: TagId, value: Option<ValueId>) -> Change;
    set_person(photos: Vec<PhotoId>, person: PersonId, present: Option<bool>) -> Change;
    replace_person(photos: Vec<PhotoId>, from: PersonId, to: PersonId) -> Change;
    describe_dates(photos: Vec<PhotoId>) -> DateSelection;
    set_dates(photos: Vec<PhotoId>, date: PartialDate, include_captured: bool) -> Change;
    clear_dates(photos: Vec<PhotoId>) -> Change;
    get_last_change() -> Option<Change>;
    undo(change: Option<ChangeId>) -> Change;

    // tags
    list_tags() -> Vec<Tag>;
    set_tag_enabled(tag: TagId, enabled: bool) -> Change;
    preview_strictness(tag: TagId, strictness: Strictness) -> StrictnessPreview;
    set_strictness(tag: TagId, strictness: Strictness) -> Change;
    update_tag(tag: TagId, definition: TagDefinition) -> Tag;
    reset_tag(tag: TagId) -> Change;
    estimate_apply(tag: TagId, target: ApplyTarget) -> ApplyEstimate;
    apply_tags(tags: Vec<TagId>, target: ApplyTarget) -> ();
    confirm_tags(tags: Vec<TagId>) -> ();
    draft_tag(request: String, insist: bool) -> DraftOutcome;
    get_unfinished_tag() -> Option<UnfinishedTag>;
    keep_unfinished_tag(tag: Option<UnfinishedTag>) -> ();
    create_tag(definition: TagDefinition) -> Tag;
    list_tag_questions(tag: TagId) -> Vec<TagQuestion>;
    answer_tag_question(tag: TagId, question: TagQuestion, answer: GuessAnswer) -> ();
    suggest_revision(tag: TagId) -> Option<TagDefinition>;
    delete_tag(tag: TagId) -> ();

    // trial
    get_trial() -> TrialOverview;
    get_trial_result(tag: TagId) -> TrialResult;
    start_trial(tag: Option<TagId>) -> JobId;
    redraw_trial() -> ();
    start_full_run() -> JobId;

    // review
    list_review_groups() -> Vec<ReviewGroup>;
    get_review_page(list: ReviewList, tag: TagId, value: ValueId, size: u32) -> ReviewPage;
    submit_review(submission: ReviewSubmission) -> ReviewOutcome;
    undo_review() -> ReviewSubmission;

    // people
    get_people() -> PeopleOverview;
    get_group(group: Group) -> GroupDetail;
    name_group(group: SeenGroup, name: String) -> NameOutcome;
    remove_name(person: PersonId) -> ();
    create_person(name: String) -> PersonId;
    merge_groups(groups: Vec<SeenGroup>, keep: Option<PersonId>) -> Change;
    move_faces(faces: Vec<FaceId>, from: Option<Group>, target: FaceTarget) -> Change;
    next_pair_question() -> Option<PairQuestion>;
    answer_pair_question(sides: [SeenGroup; 2], answer: PairAnswer) -> Change;
    answer_face_question(question: FaceQuestion, is_same: bool) -> Change;
    has_damaged_database() -> bool;
    delete_faces(names_too: bool) -> Vec<String>;

    // save
    preview_save(target: SaveTarget, options: SaveOptions) -> SavePreview;
    start_save(preview: SavePreviewId) -> JobId;
    retry_save(run: SaveRunId) -> JobId;
    list_save_runs() -> Vec<SaveRun>;
    restore_save(run: SaveRunId) -> JobId;
    resolve_interrupted_save(run: SaveRunId, choice: InterruptedChoice) -> ();

    // copy
    preview_copy(target: CopyTarget, place: Option<String>, name: Option<String>) -> CopyPreview;
    start_copy(preview: CopyPreviewId) -> JobId;
    retry_copy(run: CopyRunId) -> JobId;
    list_copy_runs() -> Vec<CopyRun>;
    open_copy_folder(run: CopyRunId) -> ();

    // models
    list_models() -> Vec<Model>;
    download_models(models: Vec<AssetId>) -> ();
    cancel_downloads() -> ();

    // settings
    get_settings() -> Settings;
    update_settings(settings: Settings) -> ();
    list_licenses() -> Vec<License>;
}

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// Opens the folder dialog and adds the folder. `None`: the user cancelled. A debug build
/// first adds the test photos without asking, see [`dev_photos`].
#[tauri::command]
async fn choose_folder(app: AppHandle, backend: State<'_, Backend>) -> AppResult<Option<FolderId>> {
    let engine = backend.engine()?;
    blocking(move || {
        if let Some(photos) = dev_photos() {
            let listed = engine.list_folders()?;
            if !listed.iter().any(|folder| Path::new(&folder.path) == photos) {
                return engine.add_folder(photos).map(Some);
            }
        }
        let chosen = app.dialog().file().blocking_pick_folder();
        chosen
            .map(|folder| engine.add_folder(to_path(folder)?))
            .transpose()
    })
    .await
}

/// Opens the folder dialog at `place`, for `preview_copy`. `None`: the user cancelled.
#[tauri::command]
async fn choose_copy_place(app: AppHandle, place: Option<String>) -> AppResult<Option<String>> {
    blocking(move || {
        let mut dialog = app.dialog().file();
        if let Some(place) = place {
            dialog = dialog.set_directory(place);
        }
        let chosen = dialog.blocking_pick_folder().map(to_path).transpose()?;
        let text = |path: PathBuf| path.into_os_string().into_string();
        let chosen = chosen.map(text).transpose();
        chosen.map_err(|_| AppError::invalid("place", "not Unicode"))
    })
    .await
}

/// Opens the file dialog and registers a model file the user already has.
#[tauri::command]
async fn choose_model_file(app: AppHandle, backend: State<'_, Backend>) -> AppResult<Option<AssetId>> {
    let engine = backend.engine()?;
    blocking(move || {
        let chosen = app
            .dialog()
            .file()
            .add_filter("GGUF", &["gguf"])
            .blocking_pick_file();
        chosen.map(|file| engine.import_model(to_path(file)?)).transpose()
    })
    .await
}

/// Newest first. When the database cannot be used, only those that would replace it well.
#[tauri::command]
async fn list_backups(backend: State<'_, Backend>) -> AppResult<Vec<Backup>> {
    let database = backend.database.clone();
    let list = match backend.engine() {
        Ok(_) => backup::list,
        Err(_) => backup::list_healthy,
    };
    blocking(move || list(&database)).await
}

/// Goes back to the newest healthy backup and restarts the app. `NotFound` without one,
/// `InvalidInput` when the database is not damaged.
#[tauri::command]
async fn restore_backup(app: AppHandle, backend: State<'_, Backend>) -> AppResult<()> {
    let database = backend.database.clone();
    blocking(move || backup::restore_at_next_start(&database)).await?;
    app.request_restart();
    Ok(())
}

/// For a damaged database without a backup: restarts the app with an empty library. The
/// damaged file is kept beside it, and photos stay as they are. `InvalidInput` when the
/// database is not damaged.
#[tauri::command]
async fn start_new_library(app: AppHandle, backend: State<'_, Backend>) -> AppResult<()> {
    let database = backend.database.clone();
    blocking(move || backup::start_new_at_next_start(&database)).await?;
    app.request_restart();
    Ok(())
}

/// Shows the log files in the Explorer. Works while the database is damaged.
#[tauri::command]
async fn open_log_folder(backend: State<'_, Backend>) -> AppResult<()> {
    let logs = backend.logs.clone();
    blocking(move || potoa_platform::open_folder(&logs)).await
}

/// Stops the jobs and closes the app.
#[tauri::command]
async fn quit(app: AppHandle, backend: State<'_, Backend>) -> AppResult<()> {
    if let Ok(engine) = backend.engine() {
        blocking(move || engine.stop_all()).await?;
    }
    app.exit(0);
    Ok(())
}

fn to_path(chosen: tauri_plugin_dialog::FilePath) -> AppResult<PathBuf> {
    chosen
        .into_path()
        .map_err(|_| AppError::invalid("path", "not a local path"))
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    match tauri::async_runtime::spawn_blocking(work).await {
        Ok(result) => result,
        Err(_) => Err(AppError::new(ErrorCode::Internal, "a command panicked")),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use specta_typescript::Typescript;

    /// `pnpm bindings` sets `UPDATE_BINDINGS` to write the file instead.
    #[test]
    fn typescript_bindings_are_up_to_date() {
        let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/api/bindings.ts");
        let folder = tempfile::tempdir().unwrap();
        let fresh = folder.path().join("bindings.ts");
        super::api().export(Typescript::default(), &fresh).unwrap();
        let fresh = fs::read_to_string(fresh).unwrap().replace("\r\n", "\n");
        if std::env::var_os("UPDATE_BINDINGS").is_some() {
            fs::write(&committed, &fresh).unwrap();
        }
        let committed = fs::read_to_string(committed)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(committed == fresh, "run `pnpm bindings`");
    }
}
