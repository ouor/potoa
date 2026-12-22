//! ExifTool as a resident process. The only code that knows its arguments and tag names.

mod attached;
mod jpeg;
mod process;
mod read;
mod tags;
mod write;

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use jpeg::XmpName;
use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::PhotoFormat,
    ports::{AssetId, AssetStore, FileMetadata, MetadataTool},
    save::{JpegBlocks, WritableFields},
};
use process::{Process, Reply};
use tags::{JSON, Tags};

/// For one file. Long enough for a big RAW on a slow disk.
const TIMEOUT: Duration = Duration::from_secs(120);

/// Each takes some 40 MB.
const MOST_IDLE: usize = 3;

pub struct ExifTool {
    assets: Arc<dyn AssetStore>,
    /// Processes without work. Requests at the same time each get their own.
    idle: Mutex<Vec<Process>>,
    last_words: Mutex<String>,
}

impl ExifTool {
    /// A process starts when a request finds none idle, also after a crash or timeout.
    pub fn new(assets: Arc<dyn AssetStore>) -> Self {
        Self {
            assets,
            idle: Mutex::default(),
            last_words: Mutex::default(),
        }
    }

    fn run(&self, arguments: &[impl AsRef<[u8]>]) -> AppResult<Reply> {
        let mut idle = self.idle().pop();
        let mut process = match idle.take_if(Process::is_running) {
            Some(process) => process,
            None => self.start()?,
        };
        let reply = process.run(arguments, TIMEOUT).map_err(|mut error| {
            if error.detail == process::STOPPED {
                let end = process.end();
                error.detail = format!("{}: {}", process::STOPPED, end.how);
                *self.last_words.lock().unwrap_or_else(PoisonError::into_inner) = end.last_words;
            }
            error
        })?;
        // Only a process that answered is used again.
        let mut idle = self.idle();
        if idle.len() < MOST_IDLE {
            idle.push(process);
        }
        Ok(reply)
    }

    fn idle(&self) -> MutexGuard<'_, Vec<Process>> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the last process that died wrote at the end. May contain paths.
    #[doc(hidden)]
    pub fn last_words_for_test(&self) -> String {
        self.last_words
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Ends the idle processes as a crash would.
    #[doc(hidden)]
    pub fn kill_for_test(&self) {
        self.idle().iter_mut().for_each(Process::kill);
    }

    fn start(&self) -> AppResult<Process> {
        let program = self
            .assets
            .path(AssetId::ExifTool)
            .ok_or_else(|| AppError::new(ErrorCode::ModelMissing, "exiftool"))?;
        Process::start(&program).map_err(|e| AppError::io(&e))
    }

    /// Reads tags of one file.
    fn tags(&self, path: &Path, options: impl IntoIterator<Item = String>) -> AppResult<Tags> {
        let [tags] = self.tags_of([path], options)?;
        Ok(tags)
    }

    /// Reads the same tags of several files. They must be readable: the error says why one
    /// is not.
    fn tags_of<const N: usize>(
        &self,
        paths: [&Path; N],
        options: impl IntoIterator<Item = String>,
    ) -> AppResult<[Tags; N]> {
        let mut arguments: Vec<_> = JSON.into_iter().map(str::to_owned).chain(options).collect();
        for path in paths {
            fs::File::open(path).map_err(|e| AppError::io(&e))?;
            arguments.extend(file_arguments(path)?);
        }
        let reply = match self.run(&arguments) {
            Err(error) if error.detail.starts_with(process::STOPPED) => self.run(&arguments)?,
            reply => reply?,
        };
        Tags::parse(&reply.output)
    }

    /// Every tag of both with its whole value, thumbnails and maker notes included, and what
    /// [`read::arguments`] asks for. The number of the copy in the names tells tags of the
    /// same name apart.
    fn everything(&self, paths: [&Path; 2]) -> AppResult<[Tags; 2]> {
        let options = [
            "-G1:4",
            "-a",
            "-b",
            "-api",
            "RequestTags=IPTCDigest",
            "-All:All",
            // Not part of "All".
            "-IPTC",
            "--System:All",
            "--ExifTool:All",
        ];
        self.tags_of(
            paths,
            options.map(str::to_owned).into_iter().chain(read::arguments()),
        )
    }

    /// Writes a new file and leaves `source` alone.
    fn write_new(&self, source: &Path, target: &Path, assignments: Vec<Vec<u8>>) -> AppResult<()> {
        let [.., name] = file_arguments(target)?;
        let mut arguments = assignments;
        // In this option `%` stands for parts of the source's name.
        arguments.extend([b"-o".to_vec(), name.replace('%', "%%").into_bytes()]);
        arguments.extend(file_arguments(source)?.map(String::into_bytes));
        self.write(arguments, target)
    }

    /// Creates `target`, or changes it, for which ExifTool swaps two files.
    fn write_in_place(&self, target: &Path, assignments: Vec<Vec<u8>>) -> AppResult<()> {
        let mut arguments = assignments;
        arguments.push(b"-overwrite_original".to_vec());
        arguments.extend(file_arguments(target)?.map(String::into_bytes));
        self.write(arguments, target)
    }

    fn write(&self, arguments: Vec<Vec<u8>>, target: &Path) -> AppResult<()> {
        let reply = self.run(&arguments)?;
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

    fn read_original(&self, path: &Path) -> AppResult<(WritableFields, Option<JpegBlocks>)> {
        let tags = self.tags(path, read::field_arguments().chain(read::iptc_arguments()))?;
        let has_broken_xmp = has_broken_xmp(path, &tags)?;
        let is_jpeg = tags.format() == Some(PhotoFormat::Jpeg);
        let blocks = is_jpeg.then(|| JpegBlocks {
            has_broken_xmp,
            ..read::iptc_block(&tags)
        });
        Ok((tags.fields(), blocks))
    }

    fn write_copy(
        &self,
        source: &Path,
        target: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()> {
        let current = self.tags(source, read::field_arguments().chain(read::iptc_arguments()))?;
        let assignments = write::assignments(&current, fields, blocks)?;
        let must_repair = has_broken_xmp(source, &current)?;
        if !assignments.is_empty() && !must_repair && has_same_extension(source, target) {
            self.write_new(source, target, assignments)?;
        } else {
            copy_new(source, target)?;
            if must_repair {
                jpeg::name_xmp(target, XmpName::Right).map_err(|e| AppError::io(&e))?;
            }
            // ExifTool refuses a source whose extension is wrong, but the copy has the right
            // one.
            if !assignments.is_empty() {
                self.write_in_place(target, assignments)?;
            }
        }
        if blocks.is_some_and(|blocks| blocks.has_broken_xmp) {
            jpeg::name_xmp(target, XmpName::Broken).map_err(|e| AppError::io(&e))?;
        }
        Ok(())
    }

    fn verify_copy(
        &self,
        source: &Path,
        copy: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()> {
        let wrong = |what: &str| AppError::new(ErrorCode::FormatUnsupported, what);
        let [before, after] = self.everything([source, copy])?;
        if after.fields() != *fields {
            return Err(wrong("the copy has other fields than planned"));
        }
        let is_photo = before.format().is_some();
        if is_photo && read::fingerprint(source, &before)? != read::fingerprint(copy, &after)? {
            return Err(wrong("the copy has another image"));
        }
        if let Some(tag) = write::first_loss(&before, &after, blocks.is_some()) {
            // The name of a metadata field, never its value.
            return Err(wrong(&format!("the copy lost {tag}")));
        }
        let attached = |path| attached::attached(path).map_err(|e| AppError::io(&e));
        if is_photo && attached(source)? != attached(copy)? {
            return Err(wrong("the copy lost data next to the picture"));
        }
        let has_right_blocks = match blocks {
            Some(blocks) => {
                let now = read::iptc_block(&after);
                // An XMP block without any tag is gone.
                let name = jpeg::find_xmp(copy).map_err(|e| AppError::io(&e))?;
                let has_right_name =
                    name.is_none_or(|(name, _)| (name == XmpName::Broken) == blocks.has_broken_xmp);
                has_right_name && (&now.iptc, &now.iptc_digest) == (&blocks.iptc, &blocks.iptc_digest)
            }
            None => write::keeps_digest(&before, &after),
        };
        if !has_right_blocks {
            return Err(wrong("the copy has a wrong IPTC block, digest or XMP name"));
        }
        Ok(())
    }

    fn create_sidecar(&self, target: &Path, fields: &WritableFields) -> AppResult<()> {
        if target.exists() {
            return Err(AppError::new(ErrorCode::FileChanged, "the sidecar exists"));
        }
        self.write_in_place(
            target,
            write::assignments(&Tags(Default::default()), fields, None)?,
        )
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
            let bytes = tags::binary(value.as_str()?)?;
            bytes.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(bytes)
        };
        tags.0
            .values()
            .filter_map(jpeg)
            .max_by_key(Vec::len)
            .ok_or_else(|| AppError::new(ErrorCode::FormatUnsupported, "RAW without a preview"))
    }
}

fn has_broken_xmp(path: &Path, tags: &Tags) -> AppResult<bool> {
    if tags.format() != Some(PhotoFormat::Jpeg) {
        return Ok(false);
    }
    let found = jpeg::find_xmp(path).map_err(|e| AppError::io(&e))?;
    Ok(found.is_some_and(|(name, _)| name == XmpName::Broken))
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
        // A virus scanner can hold a new file for a moment.
        Some(step @ ("renaming" | "opening" | "creating")) => {
            AppError::new(ErrorCode::FileInUse, format!("exiftool: {step}"))
        }
        Some(step) => AppError::new(ErrorCode::FileCorrupt, format!("exiftool did not write: {step}")),
        // The photo is fine, but there is something in it that ExifTool cannot carry over.
        None => AppError::new(ErrorCode::FormatUnsupported, "exiftool refused to write"),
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
