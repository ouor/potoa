//! The app is killed the hard way; its children have to go with it.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread::{self, sleep},
    time::{Duration, Instant},
};

use potoa_platform::{BoundChild, Pipes};

const ECHO: &str = "POTOA_TEST_ECHO";
const ROLE: &str = "POTOA_TEST_CHILD_OWNER";

fn spawn_ping() -> BoundChild {
    let ping = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32/ping.exe");
    BoundChild::spawn(
        Command::new(ping).args(["-n", "60", "127.0.0.1"]),
        Pipes::default(),
    )
    .unwrap()
}

/// Not a test by itself: `children_die_with_the_app` runs it as the app.
#[test]
fn owner_process() {
    if env::var_os(ROLE).is_none() {
        return;
    }
    let child = spawn_ping();
    println!("\nchild={}", child.id());
    sleep(Duration::from_secs(60));
}

#[test]
fn children_die_with_the_app() {
    let mut owner = Command::new(env::current_exe().unwrap())
        .args(["owner_process", "--exact", "--nocapture"])
        .env(ROLE, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let id = BufReader::new(owner.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix("child=").map(str::to_owned))
        .expect("the owner reports its child");
    assert!(is_running(&id));
    owner.kill().unwrap();
    owner.wait().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while is_running(&id) {
        assert!(Instant::now() < deadline, "the child outlived its owner");
        sleep(Duration::from_millis(50));
    }
}

/// Not a test by itself: starts children without a break until it is killed.
#[test]
fn busy_owner_process() {
    if env::var_os(ROLE).is_none() {
        return;
    }
    println!("\nready");
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    drop(spawn_ping())
                }
            });
        }
    });
}

#[test]
fn a_child_that_is_only_starting_dies_too() {
    let owners: Vec<u32> = (0..60)
        .map(|round| {
            let mut owner = Command::new(env::current_exe().unwrap())
                .args(["busy_owner_process", "--exact", "--nocapture"])
                .env(ROLE, "1")
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut lines = BufReader::new(owner.stdout.take().unwrap()).lines();
            assert!(lines.any(|line| line.unwrap() == "ready"));
            sleep(Duration::from_millis(20 + round % 13));
            owner.kill().unwrap();
            owner.wait().unwrap();
            owner.id()
        })
        .collect();
    sleep(Duration::from_secs(1));
    let query = "Get-CimInstance Win32_Process -Filter \"Name='ping.exe'\" | % ParentProcessId";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", query])
        .output()
        .unwrap();
    let parents = String::from_utf8_lossy(&out.stdout);
    let left = parents
        .lines()
        .filter(|parent| parent.trim().parse().is_ok_and(|id| owners.contains(&id)));
    assert_eq!(left.count(), 0, "children outlived their owners");
}

#[test]
fn dropping_ends_the_child() {
    let child = spawn_ping();
    let id = child.id().to_string();
    assert!(is_running(&id));
    drop(child);
    assert!(!is_running(&id));
}

/// Not a test by itself: `the_child_gets_what_it_is_given` runs it as the child.
#[test]
fn echo_process() {
    if env::var_os(ECHO).is_none() {
        return;
    }
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let arguments: Vec<_> = env::args().skip_while(|text| text != "--").skip(1).collect();
    let names = ["POTOA_TEST_ADDED", "windir", "Path"];
    let values = names.map(|name| env::var(name).ok());
    let folder = env::current_dir().unwrap();
    println!("\n{:?}", (input, arguments, values, folder));
    eprintln!("errors");
}

/// Against the standard library, which quotes and passes on in its own way.
#[test]
fn the_child_gets_what_it_is_given() {
    let folder = tempfile::tempdir().unwrap();
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["echo_process", "--exact", "--nocapture", "--"])
        .args([
            "",
            "a b",
            "\t",
            "사진 🎈",
            r"C:\with space\\",
            r"C:\no\",
            r#"\"q\\"x y"#,
            r#"a"b"#,
            "%PATH%",
            "^&|",
        ])
        .env(ECHO, "1")
        .env("POTOA_TEST_ADDED", "값 = 1")
        .env_remove("WINDIR")
        .env("path", "other")
        .current_dir(folder.path());
    let pipes = Pipes {
        stdin: true,
        stdout: true,
        stderr: true,
    };
    // More than a pipe holds.
    let text = "x".repeat(100_000);
    let mut child = BoundChild::spawn(&command, pipes).unwrap();
    let mut input = child.stdin.take().unwrap();
    let expected = {
        let mut other = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        other.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        other.wait_with_output().unwrap()
    };
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    let lines = |output: &str| {
        let line = output.lines().find(|line| line.starts_with('('));
        line.map(str::to_owned).unwrap()
    };
    let (mut output, mut errors) = (String::new(), String::new());
    child.stdout.take().unwrap().read_to_string(&mut output).unwrap();
    child.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
    assert_eq!(
        lines(&output),
        lines(&String::from_utf8(expected.stdout).unwrap())
    );
    assert!(
        output.contains(r#"[Some("값 = 1"), None, Some("other")]"#),
        "{}",
        &output[100_000..]
    );
    assert!(errors.contains("errors"));
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(5));
        sleep(Duration::from_millis(10));
    }
    assert!(child.try_wait().unwrap().unwrap().success());
    child.kill().unwrap();
}

#[test]
fn a_program_is_not_searched_for() {
    let error = BoundChild::spawn(&Command::new("ping"), Pipes::default())
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    let missing = env::temp_dir().join("potoa nothing.exe");
    let error = BoundChild::spawn(&Command::new(missing), Pipes::default())
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_long_path_is_fine() {
    let folder = tempfile::tempdir().unwrap();
    let long = folder.path().join("가".repeat(150)).join("나".repeat(150));
    fs::create_dir_all(&long).unwrap();
    let program = long.join("name.exe");
    let original = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32/hostname.exe");
    fs::copy(original, &program).unwrap();
    let pipes = Pipes {
        stdout: true,
        ..Pipes::default()
    };
    let mut child = BoundChild::spawn(&Command::new(program), pipes).unwrap();
    let mut name = String::new();
    child.stdout.take().unwrap().read_to_string(&mut name).unwrap();
    assert!(!name.trim().is_empty());
}

fn is_running(id: &str) -> bool {
    let out = Command::new("tasklist")
        .args(["/nh", "/fo", "csv", "/fi", &format!("PID eq {id}")])
        .output();
    String::from_utf8_lossy(&out.unwrap().stdout).contains(&format!("\"{id}\""))
}
