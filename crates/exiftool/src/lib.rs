//! ExifTool as a resident process. The only code that knows its arguments and tag names.

mod process;
mod read;
mod tags;
mod write;

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{AssetId, AssetStore, FileMetadata, MetadataTool},
    save::WritableFields,
};
use process::{Process, Reply};
use tags::{JSON, Tags};

/// For one file. Long enough for a big RAW on a slow disk.
const TIMEOUT: Duration = Duration::from_secs(120);

pub struct ExifTool {
    assets: Arc<dyn AssetStore>,
    process: Mutex<Option<Process>>,
    last_words: Mutex<String>,
}

impl ExifTool {
    /// The process starts with the first request and restarts after a crash or timeout.
    pub fn new(assets: Arc<dyn AssetStore>) -> Self {
        Self {
            assets,
            process: Mutex::default(),
            last_words: Mutex::default(),
        }
    }

    fn run(&self, arguments: Vec<String>) -> AppResult<Reply> {
        let mut slot = self.process.lock().unwrap_or_else(PoisonError::into_inner);
        let mut process = match slot.take_if(Process::is_running) {
            Some(process) => process,
            None => self.start()?,
        };
        let reply = process.run(&arguments, TIMEOUT).map_err(|mut error| {
            if error.detail == process::STOPPED {
                let end = process.end();
                error.detail = format!("{}: {}", process::STOPPED, end.how);
                *self.last_words.lock().unwrap_or_else(PoisonError::into_inner) = end.last_words;
            }
            error
        })?;
        // Only a process that answered is used again.
        *slot = Some(process);
        Ok(reply)
    }

    /// What the last process that died wrote at the end. May contain paths.
    #[doc(hidden)]
    pub fn last_words_for_test(&self) -> String {
        self.last_words
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Ends the process as a crash would.
    #[doc(hidden)]
    pub fn kill_for_test(&self) {
        if let Some(process) = &mut *self.process.lock().unwrap_or_else(PoisonError::into_inner) {
            process.kill();
        }
    }

    fn start(&self) -> AppResult<Process> {
        let program = self
            .assets
            .path(AssetId::ExifTool)
            .ok_or_else(|| AppError::new(ErrorCode::ModelMissing, "exiftool"))?;
        Process::start(&program).map_err(|e| AppError::io(&e))
    }

    /// Reads tags of one file. `path` must be readable: the error says why it is not.
    fn tags(&self, path: &Path, options: impl IntoIterator<Item = String>) -> AppResult<Tags> {
        fs::File::open(path).map_err(|e| AppError::io(&e))?;
        let arguments = JSON.into_iter().map(str::to_owned).chain(options);
        let arguments: Vec<_> = arguments.chain(file_arguments(path)?).collect();
        let reply = match self.run(arguments.clone()) {
            Err(error) if error.detail.starts_with(process::STOPPED) => self.run(arguments)?,
            reply => reply?,
        };
        Tags::parse(&reply.output)
    }

    /// Every tag with its whole value, thumbnails and maker notes included. The number of
    /// the copy in the names tells tags of the same name apart.
    fn everything(&self, path: &Path) -> AppResult<Tags> {
        let options = [
            "-G1:4",
            "-a",
            "-b",
            "-api",
            "RequestTags=IPTCDigest",
            "-All:All",
            "--System:All",
            "--Composite:All",
            "--ExifTool:All",
        ];
        self.tags(path, options.map(str::to_owned))
    }

    /// Writes a new file and leaves `source` alone.
    fn write_new(&self, source: &Path, target: &Path, assignments: Vec<String>) -> AppResult<()> {
        let [.., name] = file_arguments(target)?;
        let mut arguments = assignments;
        // In this option `%` stands for parts of the source's name.
        arguments.extend(["-o".to_owned(), name.replace('%', "%%")]);
        arguments.extend(file_arguments(source)?);
        self.write(arguments, target)
    }

    /// Creates `target`, or changes it, for which ExifTool swaps two files.
    fn write_in_place(&self, target: &Path, assignments: Vec<String>) -> AppResult<()> {
        let mut arguments = assignments;
        arguments.push("-overwrite_original".to_owned());
        arguments.extend(file_arguments(target)?);
        self.write(arguments, target)
    }

    fn write(&self, arguments: Vec<String>, target: &Path) -> AppResult<()> {
        let reply = self.run(arguments)?;
        let failed = reply.errors.lines().any(|line| line.starts_with("Error"));
        if failed || !target.is_file() {
            return Err(not_written(&reply.errors));
        }
        Ok(())
    }
}

impl MetadataTool for ExifTool {
    fn read(&self, paths: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        let read = |path: &&Path| read::metadata(path, &self.tags(path, read::arguments())?);
        let results: Vec<_> = paths.iter().map(read).collect();
        // Without the program no file can be read, so this is not about one file.
        match results.first() {
            Some(Err(error)) if error.code == ErrorCode::ModelMissing => Err(error.clone()),
            _ => Ok(results),
        }
    }

    fn read_fields(&self, path: &Path) -> AppResult<WritableFields> {
        Ok(self.tags(path, read::field_arguments())?.fields())
    }

    fn write_copy(&self, source: &Path, target: &Path, fields: &WritableFields) -> AppResult<()> {
        let iptc = read::field_arguments().chain(["-IPTC:All".to_owned()]);
        let assignments = write::assignments(&self.tags(source, iptc)?, fields)?;
        if !assignments.is_empty() && has_same_extension(source, target) {
            return self.write_new(source, target, assignments);
        }
        copy_new(source, target)?;
        if assignments.is_empty() {
            return Ok(());
        }
        // ExifTool refuses a source whose extension is wrong, but the copy has the right one.
        self.write_in_place(target, assignments)
    }

    fn verify_copy(&self, source: &Path, copy: &Path, fields: &WritableFields) -> AppResult<()> {
        let wrong = |what: &str| AppError::new(ErrorCode::FormatUnsupported, what);
        let (before, after) = (
            self.tags(source, read::arguments())?,
            self.tags(copy, read::arguments())?,
        );
        if after.fields() != *fields {
            return Err(wrong("the copy has other fields than planned"));
        }
        let is_photo = before.format().is_some();
        if is_photo && read::fingerprint(source, &before)? != read::fingerprint(copy, &after)? {
            return Err(wrong("the copy has another image"));
        }
        if let Some(tag) = write::first_loss(&self.everything(source)?, &self.everything(copy)?) {
            // The name of a metadata field, never its value.
            return Err(wrong(&format!("the copy lost {tag}")));
        }
        Ok(())
    }

    fn create_sidecar(&self, target: &Path, fields: &WritableFields) -> AppResult<()> {
        if target.exists() {
            return Err(AppError::new(ErrorCode::FileChanged, "the sidecar exists"));
        }
        self.write_in_place(target, write::assignments(&Tags(Default::default()), fields)?)
    }

    fn raw_preview(&self, path: &Path) -> AppResult<Vec<u8>> {
        let options = [
            "-G1:4",
            "-a",
            "-b",
            "-JpgFromRaw",
            "-JpgFromRaw2",
            "-PreviewImage",
            "-OtherImage",
        ];
        let tags = self.tags(path, options.map(str::to_owned))?;
        let jpeg = |value: &serde_json::Value| {
            let bytes = STANDARD.decode(value.as_str()?.strip_prefix("base64:")?).ok()?;
            bytes.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(bytes)
        };
        tags.0
            .values()
            .filter_map(jpeg)
            .max_by_key(Vec::len)
            .ok_or_else(|| AppError::new(ErrorCode::FormatUnsupported, "RAW without a preview"))
    }
}

/// Keeps only which step failed: the message itself quotes paths.
fn not_written(errors: &str) -> AppError {
    let steps = [
        "renaming",
        "opening",
        "creating",
        "writing",
        "reading",
        "Not a valid",
    ];
    match steps.into_iter().find(|step| errors.contains(step)) {
        // ExifTool swaps files too, and a virus scanner can hold a new file for a moment.
        Some(step @ "renaming") => AppError::new(ErrorCode::FileInUse, format!("exiftool: {step}")),
        step => AppError::new(
            ErrorCode::FileCorrupt,
            format!("exiftool did not write: {}", step.unwrap_or("unknown")),
        ),
    }
}

/// The options for file names, and the name. A full path cannot look like an option.
fn file_arguments(path: &Path) -> AppResult<[String; 5]> {
    let full = std::path::absolute(path).map_err(|e| AppError::io(&e))?;
    let name = full
        .to_str()
        .ok_or_else(|| AppError::new(ErrorCode::FormatUnsupported, "file name is not Unicode"))?;
    Ok([
        "-charset".to_owned(),
        "filename=UTF8".to_owned(),
        "-api".to_owned(),
        "WindowsLongPath=1".to_owned(),
        name.to_owned(),
    ])
}

fn has_same_extension(a: &Path, b: &Path) -> bool {
    let extension = |path: &Path| {
        let extension = path.extension()?.to_str()?.to_lowercase();
        Some(if extension == "jpeg" {
            "jpg".to_owned()
        } else {
            extension
        })
    };
    extension(a) == extension(b)
}

/// Copies the content only: attributes like "read-only" would get in the way.
fn copy_new(source: &Path, target: &Path) -> AppResult<()> {
    let copy = || {
        let mut from = fs::File::open(source)?;
        let mut to = fs::File::create_new(target)?;
        std::io::copy(&mut from, &mut to)
    };
    copy().map(|_| ()).map_err(|e| AppError::io(&e))
}
