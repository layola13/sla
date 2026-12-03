# trap 1007 Rust 侧同修报告（解析期拒非有限字面量 + 发射端兜底）

- 日期：2026-12-03 21:xx CST；场地：25027（主机名 0bjhddea-RWzdJRUy7S）；执行：ruili；指派：muse 30424（源头 30286，Kit Zig 修 28a9a310 的 Rust 对位）。
- 仓：`/home/ctyun/sa_all/sla`，main HEAD `7403394`（已合入 T16 修复）；分支 `t1007-rust-overflow`，本地提交、不 push，等 muse 决定合并。
- 结论：**修完**，三条验收全过（见 §3）。

## 1. minim 来源：自构，不是 Kit 原文（与探针一致）

- 本机中继 inbox 只找到 muse 30286 的任务描述与 Kit 30277 的修好通报（提交 28a9a310），两处均未附 minim 原文；`sa_plugin_sla` 仓 `git show 28a9a310` 只改 3 个 src 文件、未含 minim；`/media/vdb` 按名查找无 t1007 文件。
- 自构 minim（`/media/vdb/t1007-rust-probe/t1007_min1.sla`，探针报告已有；入仓副本 `crates/sla-cli/tests/fixtures/t1007_minim.sla`，cmp 逐字一致）：309 位整数部分 = "2" + 308 个 "0"，加 ".0" 成 f64 字面量，即 2e308 全展开。
- 按描述等价：Kit 提交说明原文 "A 309-digit f64 literal (2e308 in decimal expansion) overflowed parseFloat to inf"。

## 2. 修前失败证据（真败，非推断）

- 探针（`/media/vdb/t1007-rust-probe/REPORT.md`）：`sla check` rc=0、`sla build` rc=0，产物第 8 行 `tmp_0 = inf`，下游 `sa check` rc=1，`error[UnknownRegister]`，`{"trap":"UnknownRegister","trap_code":1007,...,"register":"inf","source_text":"    tmp_0 = inf"}`。
- 本轮修前复核（同一二进制 `target/debug/sla`，修前）：`sla check t1007_min1.sla` rc=0，全文 `Sla Compiler: Successfully parsed and verified syntax and types of ...`；对照 `ctrl_1p5.sla` rc=0。确认修复不存在、缺陷仍在。
- 根因：`crates/sla-parser/src/numlit.rs` `parse_float_literal`，`clean.parse::<f64>()` 溢出时返回 `Ok(inf)` 而非 Err，无错误分支；`crates/sla-codegen-text/src/codegen.rs` `emit_float_const`（1115 行）无有限性检查，`format!("{target} = {value}")` 把 `inf` 原文写入产物。

## 3. 验收（三条，muse 30424 口径）

### (a) 自构 minim 修前真败、修后真拒

修后（重建的 `target/debug/sla`，2026-12-03 21:36）：

- `sla check /media/vdb/t1007-rust-probe/t1007_min1.sla` rc=1，stderr 原文：

```
Syntax Error: failed to parse /media/vdb/t1007-rust-probe/t1007_min1.sla:4:18: error.Overflow
  |
    4 |     let x: f64 = 2000...000.0;
      |                  ^ found '2000...000.0', expected a finite f64 literal
```

- 报错码与措辞（登记用）：码 `error.Overflow`（`ParseErrorKind::Overflow`，与 Zig `ParserError.Overflow` 同名）；措辞 `expected a finite f64 literal`；位置 `4:18`（字面量起始）。
- `sla build` 同样 rc=1、同一报错，**不产生 `.sa`**（`/tmp/t1007_after.sa` 不存在），即修后无 `tmp_0 = inf` 产物可流入下游。
- 全文日志：`/media/vdb/t1007-rust-fix/minim-verify.log`。

### (b) 对照 1.5 与 f64::MAX 仍过

- `sla check ctrl_1p5.sla` rc=0；`sla check ctrl_maxf64.sla`（f64::MAX 全展开 309 位）rc=0。
- `sla build ctrl_1p5.sla` rc=0，产物 `tmp_0 = 1.5`，全文无 `inf`。

### (c) sla-cli 与 codegen-text 失败名集不增

- 基线（修前，`7403394`）：sla-parser 54+12+1+0 通过、0 败；sla-cli 75 通过 + t16 1 通过；sla-codegen-text 除 `fixture_parity` 预存 5 败外全过。基线日志：`/media/vdb/t1007-rust-fix-baseline-tests.log`、`/media/vdb/t1007-rust-fix-baseline-parser.log`。
- 预存 5 败（与本次无关，golden drift：`@import "sa_std/fmt.sai"` vs golden `"sa_std/string.sa"`）：`fixture_01_hello`、`fixture_02_arith`、`fixture_03_if_else`、`fixture_04_while_sum`、`fixture_07_functions`。
- 修后：sla-parser 56+12+1+0 通过（+2 为新增 numlit 测试）、0 败；sla-cli 75 通过 + t16 1 通过 + 新增 t1007 2 通过；sla-codegen-text 失败名集与基线逐字相同（diff 验证，仅时间戳不同）。修后日志：`/media/vdb/t1007-rust-fix-tests-parser.log`、`/media/vdb/t1007-rust-fix-tests1.log`、`/media/vdb/t1007-rust-fix-tests-cli.log`。

## 4. 修法（文件级，相对 HEAD 7403394）

- `crates/sla-parser/src/numlit.rs`（+49）：`parse_float_literal` 在 `parse::<f64>()` 成功后加有限性检查，非有限返回 `ParseError::with_expected(ParseErrorKind::Overflow, loc.start, loc.end, "a finite f64 literal")`。`ParseErrorKind::Overflow` 本已存在（与 Zig 同名），此前在 parser 内无调用点。另附 2 个单元测试（`overflowing_float_literal_is_overflow`、`finite_float_literals_still_parse`，含 f64::MAX 全展开对照）。
- `crates/sla-codegen-text/src/codegen.rs`（+72/-5）：`emit_float_const` 改为返回 `Result<()>`，非有限值返回 `TextError::Unsupported { feature: "non-finite float constant", zig_ref: "codegen.zig:796 emitFloatConst" }`，绝不发出 `inf`/`-inf`/`NaN`。3 处调用点加 `?`（`gen_literal_value` 的 `FloatVal` 分支、`emitPrimitiveCopy` 的 0.0、`stmt.rs` `gen_fresh_empty_value` 的 0.0，后两者恒有限）。另附 2 个单元测试（`non_finite_float_const_is_refused` 覆盖 inf/-inf/NaN、`finite_float_const_still_emits`）。
- `crates/sla-codegen-text/src/stmt.rs`（1 行）：调用点加 `?`。
- 回归入仓：`crates/sla-cli/tests/fixtures/t1007_minim.sla`（与探针 minim cmp 一致）+ `crates/sla-cli/tests/t1007_nonfinite_literal.rs`（2 个测试：minim check/build 皆拒且报错含 `error.Overflow`；1.5 与 f64::MAX 对照皆过）。

## 5. 落地内容

- 分支 `t1007-rust-overflow`（自 main `7403394`），本地提交、不 push：
  - 修复提交：`e139d73`（code + tests + fixture，5 文件 +244/-5）。
  - 归档提交：见下（`docs/t1007-REPORT.md`，本报告副本，cmp 一致）。
- 本报告：`/media/vdb/t1007-rust-fix/REPORT.md`。

## 6. 附带观察与未扩范围

- 指数写法 `2e308` 本身仍 rc=1（`error.InvalidCharacter`，词法器无指数扫描），与溢出问题无关，不是本次修复的覆盖面。
- 本轮只修字面量解析与发射兜底；常量折叠侧 Rust 目前无 float 折叠路径（grep 核实），Zig 修法中的“折叠不折成非有限”在 Rust 侧无对应代码，未另造。
- `fixture_parity` 预存 5 败未动（golden drift，另案）。
