//! The compiled binary's basic behaviour.

use std::process::{Command, Output};

fn diff_impact(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_diff-impact"))
        .args(args)
        .output()
        .expect("binary runs")
}

#[test]
fn version_matches_the_manifest() {
    let output = diff_impact(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim_end(),
        concat!("diff-impact ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn usage_errors_exit_with_2() {
    for args in [&[][..], &["no-such-command"], &["--no-such-flag"]] {
        let output = diff_impact(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(output.stdout.is_empty(), "args: {args:?}");
        assert!(!output.stderr.is_empty(), "args: {args:?}");
    }
}
