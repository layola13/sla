# T16 sars (Rust sla) 同步验证报告

日期：2026-12-03 14:11 CST；场地：25027；执行：主会话自办（oc-box-27 已收回）。
结论：**Rust sla 同败** —— T16 模式在 Rust 侧与 Zig 修复前同形（悬垂返回 + 双重释放），需登记缺陷，不修。

## 语料来源

- Kit 的 T16 提交 sa_plugin_sla 5ca09ca4（2026-12-03 03:36 UTC）本身只改 2 文件
  （src/codegen.zig、src/sab_codegen.zig 两文件，共 +48/-12），未含测试语料。
- minim 语料实为 /media/vdb/xiaohuoche-work/task170/wave2/strconv-fix/minim_uq.gsa
  （3,436 行）及其 gosla 生成物 minim_uq.gsa.sa（45,863 行，05:54 生成，与 .gsa 对版）。
  盘上 minim_uq.out（修前态）：T5/T10/T13/T16 FAIL，minim_uq.err：double free or corruption (fasttop)。
- T16 项（.gsa:3348-3433）：__go_m_t16，q==39 分支内层 if 调 __go_utf8_rune_count(out)
  （按值传 Vec），外层 if 尾 return GoConvBytes { v: out }。即提交信息所称最小复现。

## 整文件路线受阻（Rust 解析器两处缺口，与 T16 缺陷本身无关）

- （Rust sla，见下）rc=1：
   —— 根文件顶层 
  块不被接受；微探针证实：含 [MACRO] 的 10 行 .sla 同样拒收（Rust 只从被导入文件扫描宏，
  imported_macros.rs）。
- 删掉该 3 行死宏定义（EXPAND SLA_ARRAY_FILL_U8 在全文件出现 0 次，语义无损）后，
  下一错在 （第 8 行）："found const, expected identifier"。
  文件含 263 处 @const / 147 处 vtable（gosla 发射的 fnptr 表），Rust 解析器无此形式。
- 故整文件 45,863 行无法原样进 Rust 编译器；改走 T16 单项抽取。

## 抽取的 T16 minim：t16_minim.sla（80 行）

- 与原 __go_m_t16 逐形对照：外层  建 Vec、while 填充；
  内层 （rune_count 按值取 Vec<u8>）；
  外层尾 ；main 验 len==5 与 5 字节 hello 并打印
  T16-PASS / T16-FAIL-OK / T16-FAIL-LEN / T16-FAIL-BYTES。
- 仅用纯 SLA 形式（无 [MACRO]/@const），if 块带尾 （Rust 解析器在此处要求）。
- sha256：5676794875d2c669f87465b75dc2a5318eb3553c79839011239f98f7d8371b74

## Rust sla 二进制

- /home/ctyun/sa_all/sla @ f0c771c，（nightly 1.102.0，
  /home/ctyun/.rustup/toolchains/nightly-x86_64-unknown-linux-gnu/bin），
  产物 /home/ctyun/sa_all/sla/target/debug/sla（24,668,120 B，2026-12-03 13:50），debug 版。
- 环境：SLA_NO_FRESHNESS_CACHE=1，SA_STD_DIR=/home/ctyun/sa_all/sci/sa_std，
  SLA_STD_DIR=/home/ctyun/sa_all/sa_plugin_sla/sla_std。

## 结果表

| 路 | 命令 | rc | stdout | stderr |
|---|---|---|---|---|
| Rust 直路 | ；；运行 | build 0 / exe 0 / run 1 | T16 / T16-FAIL-BYTES | （空） |
| Rust 经 sa host | （HOME=/root，装机插件） | build 0 / run 134 | T16 / T16-FAIL-BYTES | free(): double free detected in tcache 2 |
| Zig 修复后对照 | 同文件，，HOME=/media/vdb/t16-rust-check/plhome（8683a96d 插件隔离装机，见下） | build 0 / run 0 | T16 / T16-PASS | （空） |

- Rust 发出的 SA（t16_minim.rust.sa，sha ebc62e779e96a1d4192089a6cfb450ccb5d9145e72a73f1ae8ec16081bff2749）：
  全文件仅 1 处 VEC_CLONE（行 576，@main 内  的字段移动）。
  @sla__t16 内层分支（L_THEN_30）：，
  调用前无 VEC_CLONE；@sla__rune_count 出口 ；
  随后 L_MERGE_32 把同一 tmp_50 存入返回结构（）。
  即：callee 释放缓冲、调用方返回悬垂指针——与 5ca09ca4 提交信息所述根因逐字同形。
- 直路 run rc=1 未现 abort（FAIL 分支提前 return 1，堆布局未触发 tcache 校验），
  但字节已错（T16-FAIL-BYTES、非 LEN）；经 sa host 的同一 lowering 跑出 rc=134
  与 double free 报错，与 Zig 修前签名一致。

## Zig 对照的装机经过（附带发现）

- /root 的装机插件（/root/.local/share/sa_plugins/installed/sla/current/libsla.so，
  2026-12-02 15:01，38,301,496 B）经 sap.json 帮助文本核对是 **Rust 实现**，
  不是 Zig 插件。默认 HOME 下  走的也是 Rust 编译器。
  故早先一次 "Zig 对照" 实际是 Rust 第二入口，二者同败不构成对照。
- 真 Zig 对照：sa_plugin_sla @ 8683a96d（= 5ca09ca4 + DEF-D5）工作树
  /home/ctyun/sa_all/t16-plugin-fixed（与 sci 同级以满足 ../sci 引用），
  ，HOME=/media/vdb/t16-rust-check/plhome。
  构建中途本机 VM 重启致 ssh 断开，盒上 zig 进程存活继续跑完；装机 .so
  38,679,080 B（2026-12-03 14:10，ReleaseFast 量级），与本轮构建产物 cmp 逐字节同。
  该对照 T16-PASS rc=0，证实抽取件恰为 5ca09ca4 所修模式（其注释亦点名 minim_uq T16，
  规则：非当前块定义 + block_depth > 1 即判 live）。

## 需登记

1. **Rust sla T16 同形缺陷**：by-value clone liveness 漏掉外层块 Vec（嵌套 if 内按值
   传 helper、外层 return 同一绑定）。证据：上表两路 + SA 文本（无 clone、callee free、
   悬垂返回）+ 修复后 Zig 对照 PASS。登记后由 Rust 线修，不在本件内修。
2. **Rust 解析器缺口（与 T16 无关，另记）**：根 .sla 顶层 [MACRO] 定义、@const vtable
   声明均拒收，gosla 生成物无法原样进 Rust 编译器。

## 产物（均在 /media/vdb/t16-rust-check/，未删）

- t16_minim.sla、t16_minim.rust.sa、t16_minim.rust.bin（+ .sa.bc）、
  t16_minim.zigfixed.bin（+ .sa.bc）、minim_uq.gsa / minim_uq.gsa.sa /
  minim_uq.out / minim_uq.err（原样拷贝）、minim_uq.nomac.sa（去死宏副本）、
  minim_uq.orig.sla、probe/macro_probe.sla、各 .err/.out、SHAS.txt、REPORT.md。
- plhome/：隔离装机（8683a96d Zig 插件，仅供对照复现）；/home/ctyun/sa_all/t16-plugin-fixed：
  8683a96d 工作树（未动主树，22a288d3 工作树原样保留）。

---

## Rust 侧修复（2026-12-03，ruili，muse T16 任务）

- 分支：sla 仓本地分支 `t16-clone-liveness`（HEAD f0c771c 之上，本地提交、不 push）。
  提交：`cacd7e4`（fix + 回归测试）；归档副本：sla 仓 `docs/t16-REPORT.md`。
- 修复内容：Zig 5ca09ca4 的同形移植。Rust 侧的判定谓词是
  `identifier_must_stay_live_for_later_use`（`crates/sla-codegen-text/src/liveness.rs`；
  消费点在 `call.rs:239`，clone 发射在 `clone.rs` 的 `gen_vec_clone_value`）。
  改动两处：① `Codegen` 增加 `block_depth` 字段（函数体 = 1，嵌套 if/loop 体 = 2+，
  在 `enter/exit_block_tracking` 中维护，`reset_function_state` 每函数清零）；
  ② 谓词重排为：当前块后用 → 真；当前块定义 → 假；循环回边 → 真；
  `block_depth > 1` → 真；否则假。SAB 未碰（已封存）。
  落点说明：任务书称落点为 clone.rs 的 clone liveness，实际判定谓词在
  liveness.rs（clone.rs 是 clone 发射器，不含判定）；修在判定处，发射侧不动。
- 回归测试：`crates/sla-cli/tests/t16_clone_liveness.rs`，语料
  `crates/sla-cli/tests/fixtures/t16_minim.sla` 与本 REPORT 的 `t16_minim.sla`
  逐字节相同（sha256 5676794875d2c669f87465b75dc2a5318eb3553c79839011239f98f7d8371b74）。
  未修代码上测试 FAIL（断言“@sla__t16 内 rune_count 调用前无 VEC_CLONE”），
  修后 PASS；SA_EXE 置位时含端到端运行（`sla build` → `sa build-exe <.sa>` → 运行，
  断言 rc=0 与 T16-PASS）。
- 直路验证（修后，sla 二进制 `target/debug/sla`，2026-12-03 16:55 重建）：
  `sla build` rc=0 → `sa build-exe <.sa>` rc=0 → 运行 rc=0，stdout `T16 / T16-PASS`，
  stderr 空。修前对照：build 0 / exe 0 / run 1，`T16 / T16-FAIL-BYTES`。
  发射 .sa（`t16_minim.final.sa`，sha256
  995a52f85c17a6acb7dfc994231e09c3691190639f48162407b03560bc77c891）：
  VEC_CLONE 由 1 处变为 2 处，新增 `EXPAND VEC_CLONE tmp_76, tmp_50, 1`（行 267），
  紧接 `tmp_77 = call @sla__rune_count(^tmp_76)`（行 268）；其余差异仅为 tmp
  重编号与原绑定释放点的相应移动。
- 相关测试集（修前/修后名集无新增失败）：
  `cargo test -p sla-codegen-text --no-fail-fast` 修前与修后摘要逐字相同，
  唯一失败为存量 `fixture_parity` 3/5（另 20 个测试文件全绿）；
  `cargo test -p sla-cli` 67/67 + t16 1/1（其间一次 freshness 单元测试失败，
  查明是运行环境带 `SLA_NO_FRESHNESS_CACHE=1` 所致，去掉该变量后通过，非回归）；
  `cargo test -p sla-plugin` 全绿（27+3+4+2）。
  另：`rustfmt --check`（stable 工具链）下改动处干净，剩余差异均为存量区域。

## 订正：/root 装机插件实为 Zig（修前），不是 Rust

- 本 REPORT 原文称 `/root/.local/share/sa_plugins/installed/sla/current/libsla.so`
  （38,301,496 B，2026-12-02 15:01）“经 sap.json 帮助文本核对是 Rust 实现”——有误。
  实测：该 .so 含 Zig 符号（`codegen.Codegen.identifierMustStayLiveForLaterUse`、
  `sab_codegen.Codegen.identifierMustStayLiveForLaterUse`、`src/codegen.zig`、
  `src/sab_codegen.zig`），Rust 标记 0 处；且其 `sap.json` 制品路径为
  `zig-out/lib/libsla.so`（Zig 构建布局）。2026-12-02 的构建早于 Zig 修复
  5ca09ca4（2026-12-03 03:36 UTC），故原“Rust 经 sa host”一行（build 0 / run 134，
  double free）实际测的是修前 Zig，不是 Rust 第二入口。
- Rust 插件目前无法走 `sa` host 编译：`crates/sla-plugin/src/lib.rs` 明言
  pipeline 命令（build/check/test 等）返回 `AbiStatus::Failed`（有意为之），
  且 `sla_compile_handler` 尚未导出。已在隔离 HOME
  （`/media/vdb/t16-rust-fix/rusthome`，内置修复后 Rust cdylib
  `libsla_plugin.so`，sha256 85d5c34195f15fea95504d513815b2e1eed16f652587d336efc6e7ad2beb2edc）
  实测：`sa build-exe t16_minim.sla` 与 hello 均报
  `error[SA-PLUGIN]: plugin sla failed with failed`。
  因此 Rust 修复的端到端验证以直路（`sla build` → `sa build-exe <.sa>` → 运行）
  为准；插件分发路径待 handler 移植后另验，不属 T16。
- /root 装机插件未动。备份：`/media/vdb/t16-rust-fix/libsla.so.orig-20261202`
  （sha256 83f37a7ec33250c6f00774e92509e19fb71533aec07f933dc72b51153be743c4，
  与装机文件一致）。
- 修复过程工作目录：`/media/vdb/t16-rust-fix/`（前后 .sa/.bin/日志、
  rusthome、备份均在内）；sla 仓归档副本：`docs/t16-REPORT.md`（与本文件逐字节一致，
  `cmp` 核对），在 `t16-clone-liveness` 分支上单独提交。
