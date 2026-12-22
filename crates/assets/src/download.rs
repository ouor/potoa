//! Getting one file, over an unreliable connection, and trusting it only by its hash.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use potoa_core::{AppError, AppResult, ErrorCode};
use sha2::{Digest, Sha256};
use ureq::{
    Agent,
    http::{StatusCode, header},
    tls::{RootCerts, TlsConfig, TlsProvider},
};

/// What a finished file must be.
pub struct Expected<'a> {
    pub bytes: u64,
    pub sha256: &'a str,
}

/// Attempts in a row that bring nothing before giving up.
const ATTEMPTS: u32 = 3;
const CHUNK: usize = 256 * 1024;

/// Windows' own TLS, so that the certificates of the PC apply.
pub fn agent(https_only: bool) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .https_only(https_only)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        // Not for the whole download, which can take hours.
        .timeout_per_read(Some(Duration::from_secs(20)))
        .tls_config(tls)
        .build()
        .into()
}

// As in the Windows API. Without FILE_SHARE_DELETE.
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;

/// Downloads into `part`, continuing what is there, then renames it to `target`.
pub fn download(
    agent: &Agent,
    url: &str,
    expected: &Expected<'_>,
    part: &Path,
    target: &Path,
    progress: &dyn Fn(u64),
    cancelled: &AtomicBool,
) -> AppResult<()> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|e| AppError::io(&e))?;
    }
    let mut failures = 0;
    loop {
        let before = size(part);
        if before >= expected.bytes {
            break;
        }
        match receive(agent, url, expected, part, progress, cancelled) {
            Ok(()) => {}
            Err(error) if error.code != ErrorCode::DownloadFailed => return Err(error),
            Err(error) => {
                failures = if size(part) > before { 0 } else { failures + 1 };
                if failures == ATTEMPTS {
                    return Err(error);
                }
            }
        }
    }
    install(part, target, expected, cancelled)
}

/// One request for the rest of the file. Returns early when the connection ends early.
fn receive(
    agent: &Agent,
    url: &str,
    expected: &Expected<'_>,
    part: &Path,
    progress: &dyn Fn(u64),
    cancelled: &AtomicBool,
) -> AppResult<()> {
    let failed = |what: &str| AppError::new(ErrorCode::DownloadFailed, what);
    let mut received = size(part);
    let mut request = agent.get(url);
    if received > 0 {
        request = request.header(header::RANGE, format!("bytes={received}-"));
    }
    stop_if(cancelled)?;
    let mut response = request.call().map_err(|_| failed("no connection"))?;
    let mut file = OpenOptions::new();
    file.create(true);
    match response.status() {
        StatusCode::PARTIAL_CONTENT => file.append(true),
        // The server does not continue: start again.
        StatusCode::OK => {
            received = 0;
            file.write(true).truncate(true)
        }
        status => return Err(failed(&format!("status {}", status.as_u16()))),
    };
    // Nobody may delete it meanwhile, as an import of the same model would.
    file.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    let mut file = file.open(part).map_err(|e| AppError::io(&e))?;
    let mut body = response.body_mut().as_reader();
    let mut chunk = vec![0; CHUNK];
    while received < expected.bytes {
        stop_if(cancelled)?;
        let length = body
            .read(&mut chunk)
            .map_err(|_| failed("the connection broke"))?;
        if length == 0 {
            return Err(failed("the connection ended early"));
        }
        file.write_all(&chunk[..length]).map_err(|e| AppError::io(&e))?;
        received += length as u64;
        progress(received);
    }
    Ok(())
}

/// Copies a file the user already has.
pub fn import(source: &Path, expected: &Expected<'_>, part: &Path, target: &Path) -> AppResult<()> {
    if size(source) != expected.bytes {
        return Err(AppError::new(ErrorCode::ChecksumMismatch, "size"));
    }
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|e| AppError::io(&e))?;
    }
    fs::copy(source, part)
        .map_err(|e| AppError::io(&e))
        .and_then(|_| install(part, target, expected, &AtomicBool::new(false)))
        .inspect_err(|_| {
            let _ = fs::remove_file(part);
        })
}

/// Gives the file its real name if it is the right one, and removes it if not.
fn install(part: &Path, target: &Path, expected: &Expected<'_>, cancelled: &AtomicBool) -> AppResult<()> {
    if size(part) != expected.bytes || sha256(part, cancelled)? != expected.sha256 {
        fs::remove_file(part).map_err(|e| AppError::io(&e))?;
        return Err(AppError::new(ErrorCode::ChecksumMismatch, "hash"));
    }
    let finish = || {
        OpenOptions::new().write(true).open(part)?.sync_all()?;
        fs::rename(part, target)
    };
    finish().map_err(|e| AppError::io(&e))
}

pub fn remove_if_damaged(path: &Path, expected: &Expected<'_>) -> AppResult<bool> {
    let is_right = sha256(path, &AtomicBool::new(false))? == expected.sha256;
    if !is_right {
        fs::remove_file(path).map_err(|e| AppError::io(&e))?;
    }
    Ok(!is_right)
}

fn sha256(path: &Path, cancelled: &AtomicBool) -> AppResult<String> {
    let mut file = File::open(path).map_err(|e| AppError::io(&e))?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0; 4 * CHUNK];
    loop {
        stop_if(cancelled)?;
        let length = file.read(&mut chunk).map_err(|e| AppError::io(&e))?;
        if length == 0 {
            break;
        }
        hash.update(&chunk[..length]);
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// 0 when there is no file.
pub fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |file| file.len())
}

fn stop_if(cancelled: &AtomicBool) -> AppResult<()> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(AppError::new(ErrorCode::Cancelled, "by the user"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        path::PathBuf,
        sync::{Arc, Mutex},
        thread,
    };

    use super::*;

    const CONTENT: &[u8] = b"0123456789abcdefghij";

    fn hash(content: &[u8]) -> String {
        Sha256::digest(content)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Answers each connection with the next of `replies` and keeps the ranges asked for.
    struct Server {
        url: String,
        ranges: Arc<Mutex<Vec<Option<String>>>>,
    }

    fn serve(replies: Vec<(u16, Option<usize>, Vec<u8>)>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let seen = ranges.clone();
        thread::spawn(move || {
            for (status, claimed, body) in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let head: Vec<String> = lines
                    .map_while(Result::ok)
                    .take_while(|l| !l.is_empty())
                    .collect();
                let range = head
                    .iter()
                    .find_map(|line| line.to_lowercase().strip_prefix("range: ").map(str::to_owned));
                seen.lock().unwrap().push(range);
                let length = claimed.unwrap_or(body.len());
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        Server { url, ranges }
    }

    struct Folder {
        _root: tempfile::TempDir,
        part: PathBuf,
        target: PathBuf,
    }

    fn folder() -> Folder {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("models").join("a.gguf");
        Folder {
            part: root.path().join("models").join("a.gguf.part"),
            target,
            _root: root,
        }
    }

    fn get(server: &Server, folder: &Folder, cancelled: &AtomicBool) -> AppResult<()> {
        let sha256 = hash(CONTENT);
        let expected = Expected {
            bytes: CONTENT.len() as u64,
            sha256: &sha256,
        };
        download(
            &agent(false),
            &server.url,
            &expected,
            &folder.part,
            &folder.target,
            &|_| {},
            cancelled,
        )
    }

    fn go() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn a_broken_connection_is_continued() {
        let server = serve(vec![
            (200, Some(CONTENT.len()), CONTENT[..7].to_vec()),
            (206, None, CONTENT[7..].to_vec()),
        ]);
        let folder = folder();
        get(&server, &folder, &go()).unwrap();
        assert_eq!(fs::read(&folder.target).unwrap(), CONTENT);
        assert!(!folder.part.exists());
        assert_eq!(
            *server.ranges.lock().unwrap(),
            [None, Some("bytes=7-".to_owned())]
        );
    }

    #[test]
    fn a_server_that_cannot_continue_starts_again() {
        let server = serve(vec![(200, None, CONTENT.to_vec())]);
        let folder = folder();
        fs::create_dir_all(folder.part.parent().unwrap()).unwrap();
        fs::write(&folder.part, "old").unwrap();
        get(&server, &folder, &go()).unwrap();
        assert_eq!(fs::read(&folder.target).unwrap(), CONTENT);
    }

    #[test]
    fn a_wrong_file_is_removed_and_never_installed() {
        let server = serve(vec![(200, None, vec![b'x'; CONTENT.len()])]);
        let folder = folder();
        let error = get(&server, &folder, &go()).unwrap_err();
        assert_eq!(error.code, ErrorCode::ChecksumMismatch);
        assert!(!folder.part.exists() && !folder.target.exists());
    }

    #[test]
    fn giving_up_and_cancelling_keep_what_arrived() {
        let mut replies = vec![(200, Some(CONTENT.len()), CONTENT[..5].to_vec())];
        replies.extend((0..ATTEMPTS).map(|_| (503, None, Vec::new())));
        let server = serve(replies);
        let folder = folder();
        assert_eq!(
            get(&server, &folder, &go()).unwrap_err().code,
            ErrorCode::DownloadFailed
        );
        assert_eq!(size(&folder.part), 5);
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            get(&server, &folder, &cancelled).unwrap_err().code,
            ErrorCode::Cancelled
        );
        assert_eq!(size(&folder.part), 5);
    }

    #[test]
    fn only_the_right_file_is_imported() {
        let folder = folder();
        let mine = folder._root.path().join("mine.bin");
        let sha256 = hash(CONTENT);
        let expected = Expected {
            bytes: CONTENT.len() as u64,
            sha256: &sha256,
        };
        for wrong in [&b"short"[..], &[b'x'; 20]] {
            fs::write(&mine, wrong).unwrap();
            let error = import(&mine, &expected, &folder.part, &folder.target).unwrap_err();
            assert_eq!(error.code, ErrorCode::ChecksumMismatch);
            assert!(!folder.part.exists() && !folder.target.exists());
        }
        fs::write(&mine, CONTENT).unwrap();
        import(&mine, &expected, &folder.part, &folder.target).unwrap();
        assert!(folder.target.exists() && mine.exists());
    }

    #[test]
    fn plain_http_is_refused_in_the_app() {
        let server = serve(vec![(200, None, CONTENT.to_vec())]);
        assert!(agent(true).get(&server.url).call().is_err());
    }
}
