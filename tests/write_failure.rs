//! When stdout cannot be written, the binary exits 1 and says why on stderr. `/dev/full` fails
//! every write with ENOSPC; it exists on Linux only, so this file is empty elsewhere.
#![cfg(target_os = "linux")]
// The test sends the binary's stdout to a file, which needs a spawned process.
#![allow(clippy::disallowed_methods)]

mod common;

use std::fs::OpenOptions;
use std::process::{Command, Output};

use common::{BIN, Fixture};

fn run_into_dev_full(fx: &Fixture, args: &[&str]) -> Output {
    let full = OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    let mut cmd = Command::new(BIN);
    cmd.args(args).current_dir(&fx.repo).stdout(full);
    fx.configure(&mut cmd);
    cmd.output().expect("spawn binary")
}

#[test]
fn a_failed_write_to_stdout_exits_1_with_a_message() {
    let fx = Fixture::payment();
    // `map` prints a report; `--version` prints through the argument parser's exit path.
    for args in [&["map"][..], &["--version"]] {
        let out = run_into_dev_full(&fx, args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(
            stderr.starts_with("Cannot write output: "),
            "{args:?}: {stderr}"
        );
        assert_eq!(stderr.lines().count(), 1, "{args:?}: {stderr}");
    }
}
