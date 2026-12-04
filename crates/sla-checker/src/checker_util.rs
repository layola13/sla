//! Checker free-function helpers split out of checker.rs for
//! the 700-line file cap (bodies unchanged): the extern return
//! type table, borrow-type construction, panic-builtin names.

use crate::types_util;
use sla_ast::types::{Primitive, Type};

/// Map an `.sai` ABI return spelling to a type (Zig
/// `setTypeFromAbiReturn`). Unknown spellings degrade to `infer`,
/// which the Zig helper likewise leaves unset/wildcard in practice.
///
/// DEF-BYTES-TOSTR (Rust side): a leading capability prefix is an
/// annotation on the payload type, not part of it -- Zig
/// `abiRawPayloadTypeString` (lowering_rules.zig) strips `&` / `^` /
/// `*` and a trailing fallible `!` before matching the payload, and
/// `fallible_payload_supported` (check_call_consume.rs) already
/// strips the same way. Without the strip, every `-> &ptr` extern
/// (all 26 `*_buffer_data` / `*_ptr` contracts in sci sa_std, incl.
/// `sa_fmt_buffer_data`) typed as `Infer`: the text codegen's cast
/// guard never fired for `d as u64` (an Infer source matches neither
/// the primitive nor the pointer/borrow arm), so the consuming cast
/// retired `d` and the scope-end `!d` trapped UseAfterMove; the SAB
/// layout hit `primType of non-primitive type Infer`. A `&` prefix
/// yields a borrow of the payload type (its ABI spelling IS `&ptr`,
/// cf. Zig `abiReturnTypeString` mapping `.borrow` to `"&ptr"`);
/// `^` / `*` yield the payload type itself. The bare spelling is
/// matched first so `*u8` / `*const u8` keep meaning RawPtr.
pub fn extern_ret_type(abi: &str) -> Type {
    use sla_ast::types::Primitive as P;
    let trimmed = abi.trim();
    let payload_of = |s: &str| match s {
        "" | "void" | "void_type" => Some(types_util::prim(P::VoidType)),
        "ptr" | "*u8" | "*const u8" | "raw_ptr" => Some(types_util::prim(P::RawPtr)),
        "bool" | "boolean" => Some(types_util::prim(P::Boolean)),
        "i8" => Some(types_util::prim(P::I8)),
        "i16" => Some(types_util::prim(P::I16)),
        "i32" => Some(types_util::prim(P::I32)),
        "i64" | "isize" => Some(types_util::prim(P::I64)),
        "u8" => Some(types_util::prim(P::U8)),
        "u16" => Some(types_util::prim(P::U16)),
        "u32" => Some(types_util::prim(P::U32)),
        "u64" | "usize" => Some(types_util::prim(P::U64)),
        "f32" => Some(types_util::prim(P::F32)),
        "f64" | "float" => Some(types_util::prim(P::F64)),
        "integer" => Some(types_util::prim(P::I64)),
        _ => None,
    };
    if let Some(ty) = payload_of(trimmed) {
        return ty;
    }
    let (cap, rest) = match trimmed.strip_prefix(['&', '^', '*']) {
        Some(rest) => (trimmed.as_bytes()[0] as char, rest.trim()),
        None => ('\0', trimmed),
    };
    let payload = rest.strip_suffix('!').map(str::trim).unwrap_or(rest);
    let Some(base) = payload_of(payload) else {
        return Type::Infer;
    };
    if cap == '&' && !matches!(base, Type::Primitive(P::VoidType)) {
        return Type::Borrow(Box::new(base));
    }
    base
}

/// Zig `makeBorrowType`: wrap a parameter type in a borrow unless it
/// already is one.
pub fn make_borrow_type(ty: &Type) -> Type {
    match ty {
        Type::Borrow(_) => ty.clone(),
        _ => Type::Borrow(Box::new(ty.clone())),
    }
}

/// Zig `isPanicBuiltinName` (lowering_rules.zig:4108).
pub fn is_panic_builtin_name(name: &str) -> bool {
    name == "panic" || name == "panic_msg"
}
