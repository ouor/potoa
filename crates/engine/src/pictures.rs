//! The only way image data reaches the UI: small JPEGs by id, through the photo protocol.

use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{
        Mutex, MutexGuard, PoisonError,
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{FaceId, PhotoId},
    photo::Orientation,
    ports::{CutOff, FaceBox, RgbImage},
};
use potoa_store::pictures::{self, Source, SourceFile};

use crate::{Context, Engine};

const TILE_SIDE: u32 = 320;
const FULL_SIDE: u32 = 2048;
const FACE_SIDE: u32 = 160;
const QUALITY: u8 = 85;
/// Raise when tiles have to be made again.
const TILE_VERSION: u32 = 1;
/// A big photo needs over 100 MB while it is decoded, and the grid asks for dozens.
const AT_ONCE: usize = 3;
/// More than any screen shows at once. Each one keeps a thread waiting.
const MOST_WAITING: usize = 300;

/// The path of `http://photo.localhost/<path>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// Long side 320, for grids. Cached on disk.
    Tile(PhotoId),
    /// Long side 2048, for the detail view.
    Full(PhotoId),
    /// The area of one face, 160 square.
    Face(FaceId),
}

impl FromStr for Picture {
    type Err = AppError;

    fn from_str(path: &str) -> AppResult<Self> {
        let parsed = path.split_once('/').and_then(|(kind, id)| {
            let id = id.parse().ok()?;
            match kind {
                "tile" => Some(Self::Tile(PhotoId(id))),
                "full" => Some(Self::Full(PhotoId(id))),
                "face" => Some(Self::Face(FaceId(id))),
                _ => None,
            }
        });
        parsed.ok_or_else(|| AppError::invalid("path", "unknown picture"))
    }
}

impl Engine {
    /// JPEG bytes. Works for a disconnected folder as long as the tile is cached.
    pub fn get_picture(&self, picture: Picture) -> AppResult<Vec<u8>> {
        let context = &self.context;
        match picture {
            Picture::Tile(photo) => tile(context, &source(context, photo)?),
            Picture::Full(photo) => {
                let source = source(context, photo)?;
                let full = decode(context, &source, FULL_SIDE).and_then(|image| jpeg(context, &image));
                // Better a coarse picture than none while the drive is away.
                full.or_else(|error| cached_tile(context, &source).ok_or(error))
            }
            Picture::Face(face) => {
                let (photo, area) = context.store.read(|db| pictures::face(db, face))?;
                let image = decode(context, &source(context, photo)?, side_for(&area))?;
                jpeg(context, &square_around(&image, &area))
            }
        }
    }
}

fn source(context: &Context, photo: PhotoId) -> AppResult<Source> {
    Ok(context.store.read(|db| pictures::source(db, photo))?)
}

fn tile(context: &Context, source: &Source) -> AppResult<Vec<u8>> {
    if let Some(tile) = cached_tile(context, source) {
        return Ok(tile);
    }
    let tile = jpeg(context, &decode(context, source, TILE_SIDE)?)?;
    if let Some(path) = tile_path(context, source) {
        cache(&path, &tile);
    }
    Ok(tile)
}

fn cache(path: &Path, tile: &[u8]) {
    if let Err(error) = write_whole(path, tile) {
        // Without a cache everything is slower and nothing is wrong.
        tracing::warn!(code = ?AppError::io(&error).code, "a tile was not cached");
    }
}

/// Makes the tile of a photo that a job has decoded anyway, so that it can be seen at once,
/// and also when its file is gone or edited. `orientation` is that of the decoded file.
/// The job goes on without one: nobody asked it for pictures.
pub(crate) fn keep_tile(context: &Context, photo: PhotoId, orientation: Orientation, image: &RgbImage) {
    if let Err(error) = make_tile(context, photo, orientation, image) {
        tracing::warn!(photo = photo.0, %error, "no tile from a job");
    }
}

fn make_tile(context: &Context, photo: PhotoId, orientation: Orientation, image: &RgbImage) -> AppResult<()> {
    let source = source(context, photo)?;
    // A copy of the photo that is turned another way does not decide.
    let is_main = source
        .files
        .first()
        .is_some_and(|file| file.orientation == orientation);
    let Some(path) = tile_path(context, &source).filter(|path| is_main && !path.exists()) else {
        return Ok(());
    };
    let small = context.ports.decoder.shrink(image, TILE_SIDE)?;
    cache(&path, &jpeg(context, &small)?);
    Ok(())
}

fn cached_tile(context: &Context, source: &Source) -> Option<Vec<u8>> {
    fs::read(tile_path(context, source)?).ok()
}

/// Named after the content, so a photo keeps its tile when it is saved, renamed or moved.
fn tile_path(context: &Context, source: &Source) -> Option<PathBuf> {
    let turned = source.files.first()?.orientation.exif();
    // 'format:width:height:algorithm:hash'
    let content = source.fingerprint.replace(':', "-");
    let hash = content.rsplit('-').next()?;
    let folder = context.cache.join("tiles").join(hash.get(..2)?);
    Some(folder.join(format!("{content}-{turned}-v{TILE_VERSION}.jpg")))
}

/// Other threads and the next start see the whole file or none.
fn write_whole(path: &Path, content: &[u8]) -> std::io::Result<()> {
    static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = path.with_extension(format!("{number}.part"));
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&part, content)?;
    fs::rename(&part, path)
}

/// The first file that can be read decides.
fn decode(context: &Context, source: &Source, long_side: u32) -> AppResult<RgbImage> {
    let mut result = Err(AppError::new(ErrorCode::FileMissing, "photo without a file"));
    let _turn = context.pictures.wait()?;
    for file in &source.files {
        result = decode_file(context, source, file, long_side);
        if result.is_ok() {
            break;
        }
    }
    result
}

fn decode_file(context: &Context, source: &Source, file: &SourceFile, long_side: u32) -> AppResult<RgbImage> {
    let path = Path::new(&file.path);
    if context.ports.files.stat(path)?.cloud_only {
        return Err(AppError::new(ErrorCode::FileCloudOnly, "not on this PC"));
    }
    let decoder = &context.ports.decoder;
    decoder.decode(path, source.format, file.orientation, long_side, CutOff::Show)
}

fn jpeg(context: &Context, image: &RgbImage) -> AppResult<Vec<u8>> {
    context.ports.decoder.encode_jpeg(image, QUALITY)
}

/// Room around a face, as a part of its size.
const MARGIN: f32 = 0.35;

/// Big faces need only a small photo, which is quick to decode.
fn side_for(area: &FaceBox) -> u32 {
    let part = area.width.max(area.height) * (1.0 + 2.0 * MARGIN);
    let side = FACE_SIDE as f32 / part.max(0.01);
    (side as u32).clamp(TILE_SIDE, FULL_SIDE)
}

/// A square cut around the face, moved to stay inside the photo.
fn square_around(image: &RgbImage, area: &FaceBox) -> RgbImage {
    let (width, height) = (image.width as f32, image.height as f32);
    let face = (area.width * width).max(area.height * height);
    let side = (face * (1.0 + 2.0 * MARGIN)).min(width).min(height).max(1.0) as u32;
    let start = |from: f32, length: f32, whole: u32| {
        let middle = (from + length / 2.0) * whole as f32;
        ((middle - side as f32 / 2.0).max(0.0) as u32).min(whole - side)
    };
    let left = start(area.left, area.width, image.width) as usize;
    let top = start(area.top, area.height, image.height) as usize;
    let (row, side_length) = (image.width as usize * 3, side as usize);
    let pixels = (top..top + side_length)
        .flat_map(|y| &image.pixels[y * row + left * 3..][..side_length * 3])
        .copied()
        .collect();
    RgbImage {
        width: side,
        height: side,
        pixels,
    }
}

/// The way to the decoder. Whoever came last is next: somebody who scrolls wants to see
/// where they stopped, not what they passed. The window cannot say that it gave up on a
/// picture, because WebView2 does not tell.
#[derive(Default)]
pub(crate) struct Line(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    decoding: usize,
    /// The newest last. Dropping one sends it away.
    waiting: VecDeque<Sender<()>>,
}

struct Turn<'a>(&'a Line);

impl Line {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `Cancelled` when so many came later that this picture is out of sight. The window
    /// asks again when it needs it after all.
    fn wait(&self) -> AppResult<Turn<'_>> {
        let mut state = self.lock();
        if state.decoding < AT_ONCE {
            state.decoding += 1;
            return Ok(Turn(self));
        }
        let (sender, turn) = mpsc::channel();
        state.waiting.push_back(sender);
        if state.waiting.len() > MOST_WAITING {
            state.waiting.pop_front();
        }
        drop(state);
        let passed = |_| AppError::new(ErrorCode::Cancelled, "a picture out of sight");
        turn.recv().map(|()| Turn(self)).map_err(passed)
    }

    /// For background work that uses the same files and processors. Gives up after a while,
    /// so that endless scrolling does not stop it.
    pub fn let_pass(&self) {
        const LIMIT: Duration = Duration::from_secs(1);
        let start = Instant::now();
        while self.lock().decoding > 0 && start.elapsed() < LIMIT {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        while let Some(next) = state.waiting.pop_back() {
            if next.send(()).is_ok() {
                return;
            }
        }
        state.decoding -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_kind_and_an_id_are_accepted() {
        assert_eq!("tile/7".parse(), Ok(Picture::Tile(PhotoId(7))));
        for path in [
            "",
            "tile",
            "tile/",
            "tile/-1",
            "tile/1/2",
            "file/1",
            "tile/..%2f1",
            "tile/C:\\a.jpg",
        ] {
            assert!(path.parse::<Picture>().is_err(), "{path}");
        }
    }

    #[test]
    fn the_last_picture_asked_for_comes_first_and_old_ones_are_sent_away() {
        let line = Line::default();
        let order = Mutex::new(Vec::new());
        let waiting = || line.lock().waiting.len();
        thread::scope(|scope| {
            let busy: Vec<_> = (0..AT_ONCE).map(|_| line.wait().unwrap()).collect();
            for number in 0..MOST_WAITING + 2 {
                let before = waiting();
                let (line, order) = (&line, &order);
                scope.spawn(move || {
                    let turn = line.wait();
                    order.lock().unwrap().push((number, turn.is_ok()));
                });
                // One after the other. At the end each new one sends the oldest away.
                if before < MOST_WAITING {
                    while waiting() == before {
                        thread::yield_now();
                    }
                } else {
                    while order.lock().unwrap().len() < number + 1 - MOST_WAITING {
                        thread::yield_now();
                    }
                }
            }
            // One place only, so that they come one by one.
            let mut busy = busy.into_iter();
            let _others: Vec<_> = busy.by_ref().take(AT_ONCE - 1).collect();
            drop(busy);
            while waiting() > 0 {
                thread::yield_now();
            }
        });
        let order = order.into_inner().unwrap();
        assert_eq!(order[..2], [(0, false), (1, false)]);
        assert!(order[2..].iter().all(|(_, came)| *came));
        // Whoever gets its turn writes its number while the next one may run already.
        let first: Vec<_> = order[2..12].iter().map(|(number, _)| *number).collect();
        assert!(first.iter().all(|number| *number > MOST_WAITING / 2), "{first:?}");
        assert_eq!(line.lock().decoding, 0);
    }

    #[test]
    fn faces_are_cut_as_squares_inside_the_photo() {
        let photo = RgbImage {
            width: 100,
            height: 50,
            pixels: (0..100 * 50)
                .flat_map(|n| [(n % 100) as u8, (n / 100) as u8, 0])
                .collect(),
        };
        let face = |left, top, width, height| FaceBox {
            left,
            top,
            width,
            height,
        };
        let cut = square_around(&photo, &face(0.5, 0.4, 0.1, 0.2));
        assert_eq!((cut.width, cut.height, cut.pixels.len()), (17, 17, 17 * 17 * 3));
        assert_eq!(cut.pixels[..2], [46, 16]);
        let corner = square_around(&photo, &face(0.95, 0.9, 0.1, 0.2));
        assert_eq!(corner.pixels[..2], [83, 33]);
        assert_eq!(square_around(&photo, &face(0.0, 0.0, 1.0, 1.0)).width, 50);
    }

    #[test]
    fn tiles_outlive_a_disconnected_folder() {
        let folder = tempfile::tempdir().unwrap();
        let photo = folder.path().join("a.jpg");
        let engine = crate::testing::engine(folder.path(), crate::testing::ports());
        let context = &engine.context;
        let image = RgbImage {
            width: 800,
            height: 400,
            pixels: vec![90; 800 * 400 * 3],
        };
        fs::write(&photo, jpeg(context, &image).unwrap()).unwrap();
        // Turned by 90 degrees, as its file says.
        let rows = format!(
            "INSERT INTO folder (id, path, path_key) VALUES (1, 'f', 'f');
             INSERT INTO photo (id, fingerprint, format, width, height, main_folder_key, main_name_key, ratio, created_at)
                 VALUES (1, 'jpeg:800:400:x:abcd', 'jpeg', 800, 400, '', '', 0.5, 0);
             INSERT INTO photo_file (id, photo_id, folder_id, path, path_key, size, modified_ns, status,
                 orientation, fields, parsed_name, rules_version, origin)
                 VALUES (1, 1, 1, '{0}', '{0}', 0, 0, 'present', 6, '{{}}', '', 0, 'unknown');
             INSERT INTO analysis_setup (id, purpose, model, runtime, image_side, prompt_version, question_set)
                 VALUES (1, 'faces', '', '', 0, 0, '');
             INSERT INTO face (id, photo_id, setup_id, box_left, box_top, box_width, box_height, score, embedding)
                 VALUES (1, 1, 1, 0.4, 0.4, 0.2, 0.1, 1, zeroblob(512));",
            photo.display()
        );
        context.store.write(|db| Ok(db.execute_batch(&rows)?)).unwrap();
        let size = |picture| {
            let shown = image::load_from_memory(&engine.get_picture(picture)?).unwrap();
            AppResult::Ok((shown.width(), shown.height()))
        };
        // A job that looks at the photo leaves a tile, but not from a copy turned otherwise.
        let turned = RgbImage {
            width: 400,
            height: 800,
            pixels: vec![90; 800 * 400 * 3],
        };
        let keep = |exif| keep_tile(context, PhotoId(1), Orientation::from_exif(exif), &turned);
        let has_tile = || cached_tile(context, &source(context, PhotoId(1)).unwrap()).is_some();
        keep(1);
        assert!(!has_tile());
        keep(6);
        assert!(has_tile());
        assert_eq!(size(Picture::Tile(PhotoId(1))).unwrap(), (160, 320));
        assert_eq!(size(Picture::Full(PhotoId(1))).unwrap(), (400, 800));
        let (width, height) = size(Picture::Face(FaceId(1))).unwrap();
        assert_eq!(width, height);
        assert_eq!(
            size(Picture::Tile(PhotoId(2))).unwrap_err().code,
            ErrorCode::NotFound
        );

        fs::remove_file(&photo).unwrap();
        assert_eq!(size(Picture::Tile(PhotoId(1))).unwrap(), (160, 320));
        assert_eq!(size(Picture::Full(PhotoId(1))).unwrap(), (160, 320));
        assert_eq!(
            size(Picture::Face(FaceId(1))).unwrap_err().code,
            ErrorCode::FileMissing
        );
    }
}
