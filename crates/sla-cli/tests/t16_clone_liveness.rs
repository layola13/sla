//! T16 clone-liveness regression (muse T16 task, 2026-12-03).
//!
//! The minim (`fixtures/t16_minim.sla`, byte-identical to
//! `/media/vdb/t16-rust-check/t16_minim.sla`, sha256
//! `56767948…8371b74` per that REPORT) is the smallest repro of
//! Kit's Zig fix 5ca09ca4 (`fix(codegen): clone by-value Vec when
//! used later in an enclosing block`, minim_uq T16): a Vec built in
//! an outer `if`, passed by value to a helper inside a nested `if`,
//! then returned by the outer `if`. The by-value-clone liveness
//! gate (`identifier_must_stay_live_for_later_use`, liveness.rs)
//! only scanned the current block, so no clone was emitted, the
//! callee freed the Vec, and the return handed back a dangling
//! buffer (right len, wrong bytes) plus a double-free at exit:
//! direct run rc=1 (`T16-FAIL-BYTES`), via the `sa` host rc=134
//! (`free(): double free detected in tcache 2`).
//!
//! The test asserts the emitted SA clones the Vec before the
//! by-value call inside `@sla__t16` (`EXPAND VEC_CLONE` precedes
//! `call @sla__rune_count`). On unfixed code the only `VEC_CLONE`
//! in the file sits in `@main`, so this fails; on fixed code it
//! passes. When `SA_EXE` is set (host `sa` binary path, as in the
//! repo's `corpus_sab_probe` harness), the test additionally builds
//! the emitted `.sa` to a native binary with the host and runs it
//! end to end, asserting rc=0 with `T16-PASS` on stdout.
//!
//! Note the end-to-end step deliberately compiles the emitted
//! `.sa`, not the `.sla` through the host's plugin dispatch:
//! the Rust plugin's compile handler is not ported yet
//! (`crates/sla-plugin/src/lib.rs`: pipeline commands return
//! `AbiStatus::Failed` by design, and `sla_compile_handler` is
//! not exported), so `sa build-exe <.sla>` cannot exercise the
//! Rust codegen at all. The `.sa` step is the real Rust
//! end-to-end channel (Rust emission + host native link + run).

use std::path::PathBuf;
use std::process::Command;

fn sla_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_sla"))
}

/// `SA_STD_DIR` / `SLA_STD_DIR`, from the environment when set,
/// else the sibling checkouts next to this repo
/// (`<repo>/../../sci/sa_std`, `<repo>/../../sa_plugin_sla/sla_std`).
fn std_dir(var: &str, sibling: &str) -> PathBuf {
    if let Ok(v) = std::env::var(var) {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let p = manifest.join("../../..").join(sibling);
    assert!(
        p.is_dir(),
        "{var} is not set and the default sibling checkout is missing: {}",
        p.display()
    );
    p
}

fn workdir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("t16-clone-liveness-{}", std::process::id()));
    if dir.exists() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    std::fs::create_dir_all(&dir).expect("create temp workdir");
    dir
}

fn run_checked(cmd: &mut Command, what: &str) -> std::process::Output {
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn {what}: {e}"));
    assert!(
        out.status.success(),
        "{what} failed (rc={:?})\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    out
}

#[test]
fn t16_by_value_vec_cloned_when_used_after_nested_call() {
    let dir = workdir();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/t16_minim.sla");
    let src = std::fs::read_to_string(&fixture).expect("read t16_minim.sla fixture");
    assert!(
        src.contains("fn rune_count") && src.contains("T16-PASS"),
        "fixture drift: expected the T16 minim content in {}",
        fixture.display()
    );
    let minim = dir.join("t16_minim.sla");
    std::fs::write(&minim, &src).expect("copy fixture to workdir");

    let sa_std = std_dir("SA_STD_DIR", "sci/sa_std");
    let sla_std = std_dir("SLA_STD_DIR", "sa_plugin_sla/sla_std");

    // 1. Emit SA text with the standalone Rust `sla` binary.
    let sa_out = dir.join("t16_minim.sa");
    run_checked(
        Command::new(sla_bin())
            .arg("build")
            .arg(&minim)
            .arg("--out")
            .arg(&sa_out)
            .current_dir(&dir)
            .env("SLA_NO_FRESHNESS_CACHE", "1")
            .env("SA_STD_DIR", &sa_std)
            .env("SLA_STD_DIR", &sla_std),
        "sla build",
    );
    let text = std::fs::read_to_string(&sa_out).expect("read emitted .sa");

    // 2. Inside `@sla__t16`, a VEC_CLONE must precede the by-value
    // call to `@sla__rune_count`. (Unfixed code emits no clone in
    // this function at all: the single VEC_CLONE lives in `@main`.)
    let fn_start = text
        .find("@sla__t16(")
        .expect("emitted .sa has no @sla__t16 function");
    let after = &text[fn_start..];
    let fn_end = after[1..].find("\n@").map(|i| i + 1).unwrap_or(after.len());
    let body = &after[..fn_end];
    let call = body
        .find("call @sla__rune_count")
        .expect("emitted @sla__t16 has no call to @sla__rune_count");
    assert!(
        body[..call].contains("EXPAND VEC_CLONE"),
        "T16: no VEC_CLONE before the by-value rune_count(out) call \
         in @sla__t16 (the callee frees the Vec and the outer return \
         hands back a dangling buffer)"
    );

    // 3. End-to-end run through the `sa` host, when SA_EXE is set:
    // link the JUST-EMITTED `.sa` (step 1's Rust output) to a
    // native binary and run it. This is the direct channel
    // (`sla build` -> `sa build-exe <.sa>` -> run); the plugin
    // dispatch path (`sa build-exe <.sla>`) is not used here (see
    // the header note: the Rust plugin has no compile handler yet).
    let Some(sa_exe) = std::env::var("SA_EXE").ok().filter(|v| !v.is_empty()) else {
        eprintln!("note: SA_EXE unset, skipping the end-to-end host run");
        return;
    };
    let _ = std::env::var("PATH").expect("PATH set");
    run_checked(
        Command::new(&sa_exe)
            .arg("build-exe")
            .arg(&sa_out)
            .current_dir(&dir)
            .env("SLA_NO_FRESHNESS_CACHE", "1")
            .env("SA_STD_DIR", &sa_std)
            .env("SLA_STD_DIR", &sla_std),
        "sa build-exe (host, emitted .sa)",
    );
    let exe = dir.join("t16_minim");
    assert!(exe.is_file(), "host build produced no t16_minim binary");
    let run = Command::new(&exe)
        .current_dir(&dir)
        .output()
        .expect("run t16_minim");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && stdout.contains("T16-PASS"),
        "T16 end-to-end run failed (rc={:?})\n--- stdout ---\n{}\n--- stderr ---\n{}",
        run.status.code(),
        stdout,
        String::from_utf8_lossy(&run.stderr),
    );
}
