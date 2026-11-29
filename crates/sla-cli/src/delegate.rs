//! Host delegation — mirror of `host_paths.zig`
//! `resolveSaExecutable` and the child-process tail of the
//! delegated commands in plugin_commands.zig.
//!
//! COUPLING SURFACE (the phase-4 foundation decision; full
//! evidence in the delivery REPORT): the final compile step is
//! NOT linked in. This binary shells out to the installed `sa`
//! executable exactly where the Zig plugin does:
//!   build-exe      -> `sa build-exe  <file.sa> [extra...]`
//!   build-workspace-> `sa build-exe  <file.sa> [extra...]`
//!   sab workspace  -> `sa build-exe  <managed.sab> [passthrough]`
//!   build-wasm     -> `sa build-wasm <file.sa> [extra...]`
//!   build-js       -> `sa build-js   <file.sa> [extra...]`
//!   build-c        -> `sa build-c    <file.sa> [extra...]`
//! The delegated builds default to the SA text route above; with
//! `--build-backend sab` the input is `<managed.sab>` instead.
//!   test           -> `sa test       <compiled input> [passthrough]`
//! The child inherits this process's stdio (Zig `sio.Child`
//! default), its exit code becomes the command's code, and any
//! non-exit termination maps to 1. `appendDefaultJobsAuto` in the
//! original is a deliberate no-op, so argv is the passthrough
//! verbatim.

use crate::out::zig_error_name;
use std::io::Write;

/// Zig `resolveSaExecutable` search order: SA_EXE env (if it
/// names an existing file), SCI_ROOT/zig-out/bin/sa, the
/// directory of the running executable, then each PATH entry;
/// bare "sa" as the final fallback.
pub fn resolve_sa_executable() -> String {
    if let Ok(override_path) = std::env::var("SA_EXE") {
        if !override_path.is_empty() && std::path::Path::new(&override_path).exists() {
            return override_path;
        }
    }
    if let Ok(sci_root) = std::env::var("SCI_ROOT") {
        let candidate = std::path::Path::new(&sci_root)
            .join("zig-out")
            .join("bin")
            .join("sa");
        if candidate.exists() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    if let Ok(self_path) = std::env::current_exe() {
        if let Some(self_dir) = self_path.parent() {
            let candidate = self_dir.join("sa");
            if candidate.exists() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    if let Ok(path_val) = std::env::var("PATH") {
        for entry in path_val.split(|c| c == ':' || c == ';' || c == '\n') {
            if entry.is_empty() {
                continue;
            }
            let candidate = std::path::Path::new(entry).join("sa");
            if candidate.exists() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    "sa".to_string()
}

/// Spawn `argv` with inherited stdio and wait, mirroring
/// `sio.Child.spawnAndWait`. On a spawn failure the Zig commands
/// print `Error: failed to run '<what>': error.{name}` and return
/// 1 — `what` is the caller's literal (e.g. `'sa build-exe'`,
/// `'sa build-exe' for SAB workspace output`, `'sa test'`).
pub fn run_child(argv: &[String], what: &str, stderr: &mut impl Write) -> u8 {
    run_child_with_env(argv, what, stderr, &[])
}

/// Spawn `argv` with inherited stdio and wait, plus extra env vars set on the
/// child only (inherited env otherwise unchanged; an extra var overrides a
/// same-named inherited one).
pub fn run_child_with_env(
    argv: &[String],
    what: &str,
    stderr: &mut impl Write,
    extra_env: &[(&str, &str)],
) -> u8 {
    let (exe, rest) = argv.split_first().expect("delegated argv is non-empty");
    let mut cmd = std::process::Command::new(exe);
    cmd.args(rest);
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    match cmd.status() {
        Ok(status) => match status.code() {
            Some(code) => (code & 0xff) as u8,
            None => 1,
        },
        Err(err) => {
            let _ = writeln!(
                stderr,
                "Error: failed to run {what}: error.{}",
                zig_error_name(&err)
            );
            1
        }
    }
}

/// Fixture directory for `sla test`, derived from the test file's own
/// location: `<parent-dir-of-test-file>/import_fixtures/` (canonicalized,
/// with a trailing `/`), when that directory exists. Returns None when
/// there is no `import_fixtures` sibling - the caller then leaves the
/// environment untouched. The caller is responsible for not overriding an
/// operator-set `SA_SLA_FIXTURE_DIR`.
///
/// Corpus tests resolve their fixture files through this variable (e.g.
/// `test_unit_scatter3_alloc_clone_path` panics 96201 when it is unset);
/// the census runner used to set it by hand, and a bare `sla test` left it
/// unset, so the test failed for want of an environment variable even
/// though the code under test was fine. The harness now provides it.
pub fn fixture_dir_for_test_file(file: &str) -> Option<String> {
    let parent = std::path::Path::new(file).parent()?;
    let candidate = parent.join("import_fixtures");
    if !candidate.is_dir() {
        return None;
    }
    let abs = std::fs::canonicalize(&candidate).unwrap_or(candidate);
    let mut out = abs.to_string_lossy().into_owned();
    if !out.ends_with('/') {
        out.push('/');
    }
    Some(out)
}

/// The delegated argv: [sa_exe, subcommand, input, extra...].
pub fn delegated_argv(subcommand: &str, input: &str, extra: &[String]) -> Vec<String> {
    let mut argv = vec![
        resolve_sa_executable(),
        subcommand.to_string(),
        input.to_string(),
    ];
    argv.extend_from_slice(extra);
    argv
}

// -- sars host (opt-in via `--host sars` / `SLA_HOST=sars`) -------------------
//
// The Rust `sars` binary speaks the same delegated subcommands
// (build-exe / build-wasm / build-js with `-o`), so the argv shape
// is identical; the differences are (a) executable resolution,
// (b) the std-roots env: sars resolves `sa_std/...` imports against
// the roots listed in `SA_STD`, not `SA_STD_DIR`, and (c) two SA
// text shapes the Zig flattener accepts but the sars parser /
// verifier (at sars cc0c249) rejects, adapted by
// `adapt_sa_text_for_sars` below.

use crate::options::HostKind;

/// `sars` search order: SARS_EXE env (if it names an existing
/// file), then each PATH entry; bare "sars" as the final fallback.
pub fn resolve_sars_executable() -> String {
    if let Ok(override_path) = std::env::var("SARS_EXE") {
        if !override_path.is_empty() && std::path::Path::new(&override_path).exists() {
            return override_path;
        }
    }
    if let Ok(path_val) = std::env::var("PATH") {
        for entry in path_val.split(|c| c == ':' || c == ';' || c == '\n') {
            if entry.is_empty() {
                continue;
            }
            let candidate = std::path::Path::new(entry).join("sars");
            if candidate.exists() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    "sars".to_string()
}

pub fn host_executable(host: HostKind) -> String {
    match host {
        HostKind::Sa => resolve_sa_executable(),
        HostKind::Sars => resolve_sars_executable(),
    }
}

/// The delegated argv for an explicit host: [host_exe, subcommand,
/// input, extra...].
pub fn delegated_argv_for_host(
    host: HostKind,
    subcommand: &str,
    input: &str,
    extra: &[String],
) -> Vec<String> {
    let mut argv = vec![
        host_executable(host),
        subcommand.to_string(),
        input.to_string(),
    ];
    argv.extend_from_slice(extra);
    argv
}

/// Derive the `SA_STD` roots value for a sars child from the
/// caller's environment. Returns None when `SA_STD` is already set
/// (the operator's value wins) or when no root can be derived.
/// `SA_STD_DIR` names the `sa_std` directory itself, so its parent
/// is the root that `sa_std/...` imports resolve against; a
/// `SA_STD_DIR` not ending in `sa_std` is used as-is.
pub fn derive_sa_std(
    sa_std: Option<&str>,
    sa_std_dir: Option<&str>,
    sci_root: Option<&str>,
) -> Option<String> {
    if let Some(v) = sa_std {
        if !v.is_empty() {
            return None;
        }
    }
    if let Some(dir) = sa_std_dir {
        if !dir.is_empty() {
            let path = std::path::Path::new(dir);
            if path.file_name().map(|n| n == "sa_std").unwrap_or(false) {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        return Some(parent.to_string_lossy().into_owned());
                    }
                }
            }
            return Some(dir.to_string());
        }
    }
    match sci_root {
        Some(v) if !v.is_empty() => Some(v.to_string()),
        _ => None,
    }
}

/// Extra env for a sars child: just `SA_STD`, and only when the
/// derivation produced a root the operator has not already set.
pub fn sars_child_env() -> Vec<(String, String)> {
    let sa_std = std::env::var("SA_STD").ok();
    let sa_std_dir = std::env::var("SA_STD_DIR").ok();
    let sci_root = std::env::var("SCI_ROOT").ok();
    match derive_sa_std(
        sa_std.as_deref(),
        sa_std_dir.as_deref(),
        sci_root.as_deref(),
    ) {
        Some(root) => vec![("SA_STD".to_string(), root)],
        None => Vec::new(),
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Split a trimmed line of the form `<ident> = <rest>` into
/// (ident, rest); None when the line is not an assignment shape.
fn split_assignment(trimmed: &str) -> Option<(&str, &str)> {
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0] as char) {
        return None;
    }
    let mut end = 1;
    while end < bytes.len() && is_ident_char(bytes[end] as char) {
        end += 1;
    }
    let rest = trimmed[end..].strip_prefix(" = ")?;
    Some((&trimmed[..end], rest))
}

/// A basic-block label line: `<ident>:` and nothing else.
fn is_label_line(line: &str) -> bool {
    let t = line.trim();
    match t.strip_suffix(':') {
        Some(name) => {
            !name.is_empty()
                && name.chars().all(|c| is_ident_char(c))
                && is_ident_start(name.as_bytes()[0] as char)
        }
        None => false,
    }
}

/// A function header line: `@name(` at column 0, excluding the
/// `@const` / `@import` top-level forms.
fn is_function_header(line: &str) -> bool {
    if !line.starts_with('@') || line.starts_with("@const") || line.starts_with("@import") {
        return false;
    }
    let rest = &line[1..];
    // Idents are ASCII in emitted SA, so the char count of the
    // ident prefix is also its byte count.
    let name_len = rest.chars().take_while(|&c| is_ident_char(c)).count();
    if name_len == 0 || !is_ident_start(rest.as_bytes()[0] as char) {
        return false;
    }
    rest[name_len..].starts_with('(')
}

/// Adapt SLA-emitted SA text for the sars parser/verifier. Two
/// shapes are rewritten; both are semantics-preserving because the
/// rewritten declarations are frame/global slots whose reservation
/// point is unobservable:
///
/// 1. `@const` lines indented inside a function body (sla emits
///    string-literal consts at their use site). The sars parser
///    ends the function at such a line and then rejects the rest of
///    the body as "instruction outside of function". Hoisted,
///    dedented, to just before the first function header — the
///    position the top-level vtable consts already occupy.
/// 2. `<reg> = stack_alloc <const-size>` definitions inside a
///    function body. A stack_alloc register is never `!`-released
///    (the Zig host forbids releasing stack allocations), so when
///    the definition sits in a loop body the register is still live
///    across the back-edge and the sars verifier rejects the
///    definition itself with E1006 RegisterRedefinition. Hoisting
///    the definition to the function entry (frame-slot reservation
///    at entry, exactly how a frame layout treats it) leaves one
///    dominating definition. A register is hoisted only when its
///    stack_alloc line is its sole definition in the function and
///    the size operand is a literal or a name never assigned in
///    the function (a global const such as `Slice_SIZE`); anything
///    else is left untouched and sars will reject it loudly.
///
/// Lines inside `[MACRO] ... [END_MACRO]` blocks are never touched.
pub fn adapt_sa_text_for_sars(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut removed = vec![false; lines.len()];
    // Pass 1: function regions and their hoisted stack_alloc defs.
    let mut header_idx: Vec<usize> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if is_function_header(line) {
            header_idx.push(i);
        }
    }
    let mut insert_after: Vec<(usize, Vec<String>)> = Vec::new();
    for (h, &start) in header_idx.iter().enumerate() {
        let end = if h + 1 < header_idx.len() {
            header_idx[h + 1]
        } else {
            lines.len()
        };
        // Count definitions per register within this function.
        let mut def_count: Vec<(&str, usize)> = Vec::new();
        let mut in_macro_local = false;
        for line in &lines[start..end] {
            let t = line.trim_start();
            if t.starts_with("[MACRO]") {
                in_macro_local = true;
            }
            if t.starts_with("[END_MACRO]") {
                in_macro_local = false;
                continue;
            }
            if in_macro_local {
                continue;
            }
            if let Some((name, _)) = split_assignment(line.trim()) {
                match def_count.iter_mut().find(|(n, _)| *n == name) {
                    Some(entry) => entry.1 += 1,
                    None => def_count.push((name, 1)),
                }
            }
        }
        let mut hoisted: Vec<String> = Vec::new();
        in_macro_local = false;
        for (off, line) in lines[start..end].iter().enumerate() {
            let t = line.trim_start();
            if t.starts_with("[MACRO]") {
                in_macro_local = true;
            }
            if t.starts_with("[END_MACRO]") {
                in_macro_local = false;
                continue;
            }
            if in_macro_local {
                continue;
            }
            if let Some((name, rest)) = split_assignment(line.trim()) {
                if let Some(size) = rest.strip_prefix("stack_alloc ") {
                    let size = size.trim();
                    let sole = def_count
                        .iter()
                        .find(|(n, _)| *n == name)
                        .map(|(_, c)| *c == 1)
                        .unwrap_or(false);
                    let size_is_const = !size.is_empty()
                        && size.chars().all(|c| is_ident_char(c) || c == '.')
                        && (size.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
                            || !def_count.iter().any(|(n, _)| *n == size));
                    if sole && size_is_const {
                        hoisted.push(line.trim().to_string());
                        removed[start + off] = true;
                    }
                }
            }
        }
        if !hoisted.is_empty() {
            // Insert at the function entry: right after the header,
            // or after its first label line when the body opens with
            // one (emitted bodies begin with `L_ENTRY:`) — inserting
            // before that label would put the definitions outside
            // any basic block, which sars rejects (it synthesizes an
            // entry block and the explicit label then duplicates).
            let at = if start + 1 < lines.len() && is_label_line(lines[start + 1]) {
                start + 1
            } else {
                start
            };
            insert_after.push((at, hoisted));
        }
    }
    // Pass 2: indented @const lines, hoisted before the first
    // function header.
    let mut consts: Vec<String> = Vec::new();
    let mut in_macro = false;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if t.starts_with("[MACRO]") {
            in_macro = true;
        }
        if t.starts_with("[END_MACRO]") {
            in_macro = false;
            continue;
        }
        if in_macro || removed[i] {
            continue;
        }
        if line.len() > t.len() && t.starts_with("@const ") {
            consts.push(t.to_string());
            removed[i] = true;
        }
    }
    // Emit.
    let first_header = header_idx.first().copied();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    let mut consts_placed = false;
    for (i, line) in lines.iter().enumerate() {
        if Some(i) == first_header && !consts_placed {
            out.extend(consts.iter().cloned());
            consts_placed = true;
        }
        if removed[i] {
            continue;
        }
        out.push(line.to_string());
        if let Some((_, hoisted)) = insert_after.iter().find(|(at, _)| *at == i) {
            for h in hoisted {
                out.push(format!("    {h}"));
            }
        }
    }
    if !consts_placed {
        let mut with_consts = consts;
        with_consts.extend(out);
        out = with_consts;
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sa_executable_resolution_shape() {
        let exe = resolve_sa_executable();
        assert!(!exe.is_empty());
    }

    #[test]
    fn delegated_argv_layout() {
        let argv = delegated_argv("build-exe", "x.sab", &["-o".to_string(), "app".to_string()]);
        assert_eq!(argv.len(), 5);
        assert_eq!(argv[1], "build-exe");
        assert_eq!(argv[2], "x.sab");
        assert_eq!(argv[3], "-o");
    }

    #[test]
    fn fixture_dir_derives_from_test_file_sibling() {
        let base = std::env::temp_dir().join("sla_fixture_dir_test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("import_fixtures")).unwrap();
        let test_file = base.join("test_unit_scatter3_alloc_clone_path.sla");
        let got = fixture_dir_for_test_file(test_file.to_str().unwrap()).unwrap();
        assert!(got.ends_with('/'), "fixture dir must end with '/': {got}");
        assert!(got.contains("import_fixtures"), "got: {got}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sars_argv_and_sa_std_derivation() {
        let argv = delegated_argv_for_host(
            HostKind::Sars,
            "build-exe",
            "x.sa",
            &["-o".to_string(), "app".to_string()],
        );
        assert_eq!(argv.len(), 5);
        assert!(argv[0].ends_with("sars"), "argv[0]: {}", argv[0]);
        assert_eq!(argv[1], "build-exe");
        // Operator-set SA_STD wins: no override is produced.
        assert_eq!(derive_sa_std(Some("/roots"), Some("/x/sa_std"), None), None);
        // SA_STD_DIR names the sa_std dir; its parent is the root.
        assert_eq!(
            derive_sa_std(None, Some("/content/sa_all/sci/sa_std"), None).as_deref(),
            Some("/content/sa_all/sci")
        );
        // A SA_STD_DIR not ending in sa_std is used as-is.
        assert_eq!(
            derive_sa_std(None, Some("/opt/std"), None).as_deref(),
            Some("/opt/std")
        );
        // SCI_ROOT is the fallback; nothing set derives nothing.
        assert_eq!(
            derive_sa_std(None, None, Some("/sci")).as_deref(),
            Some("/sci")
        );
        assert_eq!(derive_sa_std(None, None, None), None);
    }

    #[test]
    fn adapt_hoists_inline_const_and_loop_stack_alloc() {
        // The two sars-rejected shapes in one minim: an indented
        // @const inside the body, and a stack_alloc slot defined
        // in a loop body and never released.
        let src = "@import \"sa_std/io/print.sai\"\n@const VT = vtable { call = @main }\n@main() -> i32:\nL_ENTRY:\n    j = 0\n    jmp L_HEAD\nL_HEAD:\n    c = slt j, 3\n    br c -> L_BODY, L_EXIT\nL_BODY:\n    !c\n    x = stack_alloc 1\n    a = 1\n    store x+0, a as u8\n    br a -> L_RHS, L_MERGE\nL_RHS:\n    @const S_0 = utf8:\"hi\"\n    b = 0\n    store x+0, b as u8\n    jmp L_MERGE\nL_MERGE:\n    v = load x+0 as u8\n    j = add j, 1\n    jmp L_HEAD\nL_EXIT:\n    return j\n";
        let out = adapt_sa_text_for_sars(src);
        // The const is top-level now, before the function header.
        let const_pos = out.find("@const S_0 = utf8:\"hi\"").unwrap();
        let fn_pos = out.find("@main() -> i32:").unwrap();
        assert!(const_pos < fn_pos, "out:\n{out}");
        assert!(!out.contains("    @const S_0"), "out:\n{out}");
        // The stack_alloc def moved to the function entry: after
        // the header AND after its opening label (a definition
        // before `L_ENTRY:` would sit outside any basic block).
        let alloc_pos = out.find("x = stack_alloc 1").unwrap();
        let entry_pos = out.find("L_ENTRY:").unwrap();
        let body_pos = out.find("L_BODY:").unwrap();
        assert!(alloc_pos > entry_pos && alloc_pos < body_pos, "out:\n{out}");
        // Exactly one definition of x remains.
        assert_eq!(out.matches("x = stack_alloc 1").count(), 1);
    }

    #[test]
    fn adapt_leaves_multiply_defined_registers_alone() {
        // A register with a second definition is not hoisted.
        let src = "@f() -> i32:\nL_ENTRY:\n    x = stack_alloc 1\n    x = 3\n    return x\n";
        let out = adapt_sa_text_for_sars(src);
        assert_eq!(out, src);
    }

    #[test]
    fn fixture_dir_none_without_sibling() {
        let base = std::env::temp_dir().join("sla_fixture_dir_test_no_sib");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let test_file = base.join("some_test.sla");
        assert!(fixture_dir_for_test_file(test_file.to_str().unwrap()).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }
}
