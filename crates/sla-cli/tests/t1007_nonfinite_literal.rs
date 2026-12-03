//! trap 1007 Rust-side regression (muse 30424, 2026-12-03).
//!
//! A 309-digit f64 literal (2e308 in decimal expansion) overflowed
//! Rust's `str::parse::<f64>` to `inf` and was emitted verbatim
//! (`tmp_0 = inf`), which the `sa` host rejects with trap 1007
//! UnknownRegister. The Zig side fixed this in sa_plugin_sla
//! 28a9a310 (parse-time `ParserError.Overflow`); the Rust parser
//! had no corresponding check (`crates/sla-parser/src/numlit.rs`
//! `parse_float_literal`). The fix rejects non-finite literals at
//! parse time with `ParseErrorKind::Overflow`, and
//! `emit_float_const` refuses non-finite values as a backup guard.
//!
//! The minim (`fixtures/t1007_minim.sla`) is self-constructed
//! (Kit's original minim was not found in the relay or in
//! 28a9a310), byte-identical to
//! `/media/vdb/t1007-rust-probe/t1007_min1.sla`.

use std::path::PathBuf;
use std::process::Command;

fn sla_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sla"))
}

fn workdir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("t1007-nonfinite-{}", std::process::id()));
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).expect("create temp workdir");
    dir
}

fn check(path: &PathBuf, dir: &PathBuf) -> std::process::Output {
    Command::new(sla_bin())
        .arg("check")
        .arg(path)
        .current_dir(dir)
        .env("SLA_NO_FRESHNESS_CACHE", "1")
        .output()
        .expect("spawn sla check")
}

#[test]
fn overflowing_float_literal_is_rejected_with_overflow() {
    let dir = workdir();
    let fixture =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/t1007_minim.sla");
    let src = std::fs::read_to_string(&fixture).expect("read t1007_minim.sla fixture");
    assert!(
        src.contains("200000000000000000000000000000"),
        "fixture drift: expected the 309-digit literal in {}",
        fixture.display()
    );
    let minim = dir.join("t1007_minim.sla");
    std::fs::write(&minim, &src).expect("copy fixture to workdir");

    let out = check(&minim, &dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !out.status.success(),
        "sla check must reject the overflowing literal (rc=0 before the fix)\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    );
    assert!(
        stderr.contains("error.Overflow"),
        "rejection must carry the Overflow code for registration\n--- stderr ---\n{stderr}"
    );

    // `sla build` must refuse too, and emit no `.sa` containing `inf`.
    let sa_out = dir.join("t1007_minim.sa");
    let build = Command::new(sla_bin())
        .arg("build")
        .arg(&minim)
        .arg("--out")
        .arg(&sa_out)
        .current_dir(&dir)
        .env("SLA_NO_FRESHNESS_CACHE", "1")
        .output()
        .expect("spawn sla build");
    assert!(
        !build.status.success(),
        "sla build must reject the overflowing literal"
    );
    if sa_out.is_file() {
        let text = std::fs::read_to_string(&sa_out).expect("read emitted .sa");
        assert!(!text.contains("= inf"), "emitted .sa must not contain `= inf`");
    }
}

const CTRL_1P5: &str = "fn main() -> i32 {\n    let x: f64 = 1.5;\n    if x > 0.0 { return 0; };\n    return 1;\n}\n";

#[test]
fn finite_float_controls_still_pass() {
    let dir = workdir();
    // 1.5.
    let c1 = dir.join("ctrl_1p5.sla");
    std::fs::write(&c1, CTRL_1P5).expect("write ctrl_1p5");
    let out = check(&c1, &dir);
    assert!(
        out.status.success(),
        "1.5 control must pass\n--- stderr ---\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // f64::MAX in full decimal expansion (309 digits) stays finite.
    let max_lit = format!("17976931348623157{}.0", "0".repeat(292));
    let c2 = dir.join("ctrl_maxf64.sla");
    std::fs::write(
        &c2,
        format!("fn main() -> i32 {{\n    let x: f64 = {max_lit};\n    if x > 0.0 {{ return 0; }};\n    return 1;\n}}\n"),
    )
    .expect("write ctrl_maxf64");
    let out = check(&c2, &dir);
    assert!(
        out.status.success(),
        "f64::MAX control must pass\n--- stderr ---\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
