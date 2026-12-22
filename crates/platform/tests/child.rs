//! The app is killed the hard way; its children have to go with it.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    env,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    thread::{self, sleep},
    time::{Duration, Instant},
};

use potoa_platform::BoundChild;

const ROLE: &str = "POTOA_TEST_CHILD_OWNER";

fn spawn_ping() -> BoundChild {
    BoundChild::spawn(
        Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null()),
    )
    .unwrap()
}

/// Not a test by itself: `children_die_with_the_app` runs it as the app.
#[test]
fn owner_process() {
    if env::var_os(ROLE).is_none() {
        return;
    }
    let mut child = spawn_ping();
    println!("\nchild={}", child.process().id());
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
    let mut child = spawn_ping();
    let id = child.process().id().to_string();
    assert!(is_running(&id));
    drop(child);
    assert!(!is_running(&id));
}

fn is_running(id: &str) -> bool {
    let out = Command::new("tasklist")
        .args(["/nh", "/fo", "csv", "/fi", &format!("PID eq {id}")])
        .output();
    String::from_utf8_lossy(&out.unwrap().stdout).contains(&format!("\"{id}\""))
}
