//! Text-road gap regressions (2026-11-30 line): three emission /
//! checker surfaces the SA text route registered as uncovered in
//! the sla rehabilitation round (SLA-TEXT-FIX-RESULT leftovers
//! 1-3). Each test runs the real chain — parse, check, text
//! generate — on a std-free source shaped like the original
//! failure. All three fail on the base tree:
//!   1. copy-struct assign from a non-identifier value died in
//!      codegen with `UnsupportedFeature: assign into copy-struct
//!      target (deep-copy family)` (the psa w3.sla PsaVal shape);
//!   2. owned `String::as_ptr()` fell to the macro catch-all and
//!      emitted `EXPAND as_ptr`, a macro in no std tree (host
//!      UndefinedMacro 1060 at assembly);
//!   3. raw-pointer `.sub(n)` was rejected by the checker
//!      (`Undefined call: sub`) and had no codegen arm.

use sla_ast::node::Node;
use sla_checker::Checker;

/// CheckInfo adapter — the same wiring shape as sla-cli's
/// pipeline::checker_info (which is pub(crate) there): the
/// checked-program boundary the text tail consumes, including the
/// `tc.structs` projection back to AST decls.
struct CheckerInfo<'c> {
    checker: &'c Checker,
    decls: std::collections::HashMap<String, sla_ast::StructDecl>,
}

impl<'c> CheckerInfo<'c> {
    fn new(checker: &'c Checker) -> Self {
        let decls = checker
            .structs
            .iter()
            .map(|(name, info)| {
                (
                    name.clone(),
                    sla_ast::StructDecl {
                        name: name.clone(),
                        derives: info.derives.clone(),
                        generics: info.generics.clone(),
                        fields: info
                            .fields
                            .iter()
                            .map(|(field_name, field_ty)| sla_ast::Field {
                                name: field_name.clone(),
                                ty: Box::new(field_ty.clone()),
                            })
                            .collect(),
                        is_union: info.is_union,
                        is_opaque: info.is_opaque,
                    },
                )
            })
            .collect();
        CheckerInfo { checker, decls }
    }
}

impl sla_lowering::CheckInfo for CheckerInfo<'_> {
    fn expr_type(&self, node: &Node) -> Option<&sla_ast::Type> {
        self.checker.expr_types.get(&sla_lowering::node_key(node))
    }
    fn overload_call_symbol(&self, node: &Node) -> Option<&str> {
        self.checker
            .overload_call_symbols
            .get(&sla_lowering::node_key(node))
            .map(|s| s.as_str())
    }
    fn cleanups(&self, stmt: &Node) -> Option<&[String]> {
        self.checker
            .cleanups
            .get(&sla_lowering::node_key(stmt))
            .map(Vec::as_slice)
    }
    fn phi_cleanups(&self, stmt: &Node) -> Option<&[String]> {
        self.checker
            .phi_cleanups
            .get(&sla_lowering::node_key(stmt))
            .map(Vec::as_slice)
    }
    fn await_cleanups(&self, expr: &Node) -> Option<&[String]> {
        self.checker
            .await_cleanups
            .get(&sla_lowering::node_key(expr))
            .map(Vec::as_slice)
    }
    fn match_arm_exit_cleanups(&self, expr: &Node, arm: usize) -> Option<&[String]> {
        self.checker
            .match_arm_exit_cleanups
            .get(&sla_lowering::node_key(expr))?
            .get(arm)
            .map(Vec::as_slice)
    }
    fn select_arm_exit_cleanups(&self, stmt: &Node, arm: usize) -> Option<&[String]> {
        self.checker
            .select_arm_exit_cleanups
            .get(&sla_lowering::node_key(stmt))?
            .get(arm)
            .map(Vec::as_slice)
    }
    fn type_is_copy_value(&self, ty: &sla_ast::Type) -> bool {
        self.checker.type_is_copy(ty)
    }
    fn is_extern_func(&self, name: &str) -> bool {
        self.checker.extern_funcs.contains_key(name)
    }
    fn is_macro(&self, name: &str) -> bool {
        self.checker.macros.contains_key(name)
    }
    fn macro_decl(&self, name: &str) -> Option<&sla_ast::MacroDecl> {
        self.checker.macros.get(name)
    }
    fn macro_call_try_cleanups(&self, call: &Node) -> Option<&[String]> {
        self.checker
            .macro_call_try_cleanups
            .get(&sla_lowering::node_key(call))
            .map(Vec::as_slice)
    }
    fn call_arg_array_to_slice_borrow(&self, arg: &Node) -> bool {
        self.checker.is_array_to_slice_borrow_arg(arg)
    }
    fn expr_type_by_key(&self, key: usize) -> Option<&sla_ast::Type> {
        self.checker.expr_types.get(&key)
    }
    fn struct_decl(&self, name: &str) -> Option<&sla_ast::StructDecl> {
        self.decls.get(name)
    }
}

fn check_and_generate(source: &str) -> Result<String, String> {
    let node = sla_parser::parse_program(source).map_err(|e| format!("parse: {e}"))?;
    let Node::Program(program) = &node else {
        return Err("parser root must be a Program".to_string());
    };
    let mut checker = Checker::new();
    checker
        .check_program(program)
        .map_err(|e| format!("check: {}", e.message))?;
    let info = CheckerInfo::new(&checker);
    sla_codegen_text::generate(&node, &info).map_err(|e| format!("codegen: {e}"))
}

/// Gap 1: assign into a `@derive(copy)` struct target from a
/// struct literal, a call result, a field read, and across an
/// if/else join — every non-identifier value shape must take the
/// generic assign cascade (Zig assign_stmt), not the unsupported
/// error. The identifier shape (`out = a`) is covered by the
/// mirrored corpus reg3 test.
#[test]
fn copy_struct_assign_non_identifier_values_emit() {
    let source = r#"
@derive(copy)
struct GPoint { x: i64, y: i64 }

struct GHolder { p: GPoint, n: i64 }

fn make_point() -> GPoint { return GPoint { x: 3, y: 4 }; }

fn pick(flag: bool) -> i64 {
    let p: GPoint = GPoint { x: 1, y: 2 };
    if flag { p = make_point(); } else { p = GPoint { x: 10, y: 20 }; };
    return p.x + p.y;
}

fn field_pick() -> i64 {
    let h: GHolder = GHolder { p: GPoint { x: 5, y: 6 }, n: 7 };
    let p: GPoint = GPoint { x: 1, y: 2 };
    p = h.p;
    return p.x + p.y + h.p.x;
}

fn main() -> i32 { return 0; }
"#;
    let out = check_and_generate(source)
        .expect("copy-struct assigns from non-identifier values must emit on the text backend");
    assert!(
        !out.contains("UnsupportedFeature"),
        "emission must not contain the unsupported marker:\n{out}"
    );
}

/// Gap 2: owned `String` receiver `.as_ptr()` must emit the
/// Vec-backed buffer projection STRING_BUF_AS_PTR (the Zig
/// isStringLikeType / isFormatStringType arm), never the bare
/// catch-all `EXPAND as_ptr`.
#[test]
fn owned_string_as_ptr_emits_string_buf_as_ptr() {
    let source = r#"
fn f(s: String) -> i32 {
    let p = s.as_ptr();
    return 0;
}

fn main() -> i32 { return 0; }
"#;
    let out = check_and_generate(source)
        .expect("String as_ptr must emit on the text backend");
    assert!(
        out.contains("EXPAND STRING_BUF_AS_PTR "),
        "expected STRING_BUF_AS_PTR for owned String as_ptr, got:\n{out}"
    );
    assert!(
        !out.contains("EXPAND as_ptr "),
        "must not emit the bare-name EXPAND catch-all, got:\n{out}"
    );
}

/// Gap 3: raw-pointer `.sub(n)` — the checker must type it (the
/// `add` twin) and the text backend must emit the negated scaled
/// offset into ptr_add (SA has no ptr_sub instruction), never the
/// catch-all `EXPAND sub`.
#[test]
fn pointer_sub_emits_negated_ptr_add() {
    let source = r#"
fn main() -> i32 {
    let data: [i32; 4] = [1, 2, 3, 4];
    let p = data.as_ptr().add(3);
    let q = p.sub(2);
    let v = unsafe { *q };
    return v;
}
"#;
    let out = check_and_generate(source)
        .expect("pointer sub must check and emit on the text backend");
    assert!(
        out.contains("sub 0,"),
        "expected a negated offset (`sub 0, x`) for pointer sub, got:\n{out}"
    );
    assert!(
        out.contains("ptr_add"),
        "expected ptr_add for pointer sub, got:\n{out}"
    );
    assert!(
        !out.contains("EXPAND sub "),
        "must not emit the bare-name EXPAND catch-all, got:\n{out}"
    );
}

/// PhiStateConflict 1015 (psa `__psa_m_split`; minim G10 from the
/// phi1015 triage): a repeated-let alias -- `i` declared twice in one
/// function -- read by copy in one if-branch (`start = i` after
/// `i = i + sn`) must not be ledger-marked consumed: the read yields
/// the alias register itself, not a fresh temporary. Pre-fix,
/// `stored_identifier_needs_release` compared the value register
/// against the source NAME, so every alias copy read counted as a
/// move; branch compensation then released the else branch's freshly
/// rebound alias register at its block tail, and the host verifier
/// trapped 1015 at the merge (else path Consumed, merge path
/// Active). The end-to-end trap is proven by running minim G10
/// through `sla build-exe`; this test pins the emission invariant:
/// within any label segment, the register of the segment's last
/// assignment is never released after that assignment.
#[test]
fn alias_copy_read_in_branch_emits_no_post_rebind_release() {
    let source = r#"
fn probe(n: i64, sn: i64) -> i64 {
    if n == 999 {
        let i: i64 = 0;
        let a: i64 = i;
        return a;
    };
    let start: i64 = 0;
    let i: i64 = 0;
    if n == 5 {
        i = i + sn;
        start = i;
    } else {
        i = i + 1;
    };
    return i + start;
}

fn main() -> i32 { return 0; }
"#;
    let out = check_and_generate(source)
        .expect("alias copy-read branch shape must emit on the text backend");
    // Walk label segments; a segment ends at a jump/branch/return
    // line or at the next label.
    let mut last_assign: Option<(usize, String)> = None;
    for (idx, line) in out.lines().enumerate() {
        let t = line.trim();
        let is_label = t.starts_with("L_") && t.ends_with(':');
        let is_terminator = t.starts_with("jmp ")
            || t.starts_with("br ")
            || t.starts_with("return");
        if is_label || is_terminator {
            if let Some((assign_idx, reg)) = &last_assign {
                let release = format!("!{reg}");
                assert!(
                    !out.lines().take(idx).skip(assign_idx + 1).any(|l| l.trim() == release),
                    "segment releases rebound register {reg} after its rebind:\n{out}"
                );
            }
            last_assign = None;
            if is_label {
                continue;
            }
        }
        if let Some((lhs, _)) = t.split_once(" = ") {
            let lhs = lhs.trim();
            if !lhs.is_empty() && lhs.chars().all(|c| c.is_alphanumeric() || c == '_') {
                last_assign = Some((idx, lhs.to_string()));
            }
        }
    }
}

/// DEF-CAST-RETURN-IDENTITY (gostd errors.sla `__go_err_node`):
/// `return e as *GosError` -- a pointer-carrier identity cast
/// yields the operand register itself, so the function tail
/// cleanup must transfer the binding, not release it. Pre-fix, the
/// tail planner only recognised a bare-identifier / ^identifier
/// result, planned a release for the cast result, and the emitted
/// `!e` / `return e` pair trapped UseAfterMove (1009) in the host
/// verifier at build-exe (both frontends). This test pins the
/// emission invariant: the register returned through an identity
/// cast chain is never released in its function.
#[test]
fn cast_return_of_ptr_param_emits_no_release_before_return() {
    let source = r#"
struct ErrNode { v: i64 }

fn as_node(e: ptr) -> *ErrNode {
    return e as *ErrNode;
}

fn as_node_chained(e: ptr) -> ptr {
    return e as *ErrNode as ptr;
}

fn main() -> i32 { return 0; }
"#;
    let out = check_and_generate(source)
        .expect("ptr identity cast return must emit on the text backend");
    assert!(
        !out.lines().any(|l| l.trim() == "!e"),
        "identity-cast return must not release the returned register:\n{out}"
    );
    assert!(
        out.contains("return e"),
        "expected the identity cast to return the operand register:\n{out}"
    );
}
