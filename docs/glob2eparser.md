# Glob-to-Everything 查询编译器：调研报告

> 调研日期：2026-03-25
> 目标：评估将 Unix glob 模式（`*`、`**`、`?`、`[abc]`、`{a,b}`）编译为 Everything 搜索语法的可行性

---

## 目录

1. [需求背景](#1-需求背景)
2. [Everything 搜索语法与 Unix Glob 的语义差异](#2-everything-搜索语法与-unix-glob-的语义差异)
3. [现有 Rust Glob 库调研](#3-现有-rust-glob-库调研)
4. [Glob-to-Everything 现有实现调研](#4-glob-to-everything-现有实现调研)
5. [推荐实现方案：轻量转换层](#5-推荐实现方案轻量转换层)
6. [性能分析](#6-性能分析)
7. [风险与待验证项](#7-风险与待验证项)

---

## 1. 需求背景

MCP 工具的使用者（LLM agent）倾向使用 Unix glob 通配符（如 `src/**/*.rs`）来描述文件搜索意图。

Everything 1.5 的默认搜索语法中 `*`、`**`、`?` 的语义与 Unix glob **高度一致**（这是相对于 Everything 1.4 的重大变化）：

- Everything 1.5 的 `*` **不穿越路径分隔符** `\`（与 Unix glob `*` 一致）
- Everything 1.5 的 `**` **穿越路径分隔符**（与 Unix glob `**` 一致）
- Everything 1.5 的 `?` **不匹配路径分隔符** `\`（与 Unix glob `?` 一致）
- Everything 1.4 的 `*` 穿越路径分隔符，1.5 改变了此行为（可通过 `wildcards_star_all=true` 恢复旧行为）

由于核心通配符语义已对齐，很多 glob 模式可以**直接透传**给 Everything 搜索。但仍存在以下差异需要编译层处理：

- `[abc]` 字符类：默认搜索不支持，需使用 `wildcards:` 修饰符或 PCRE 回退
- `{a,b}` 大括号展开：不支持，需展开为 `|` OR 运算符
- 路径匹配模式切换：查询中包含 `\` 或 `**` 会自动触发全路径匹配模式
- "Match whole filename when using wildcards" 选项影响通配符匹配范围

---

## 2. Everything 搜索语法与 Unix Glob 的语义差异

### 2.1 通配符语义对比（Everything 1.5 vs Unix Glob）

> **重要**：Everything 1.5 相比 1.4 做了重大改变——`*` 不再穿越路径分隔符。这使得核心通配符语义与 Unix glob **一致**。
>
> 来源：void (开发者) 官方发帖 — [voidtools forum t=9795](https://www.voidtools.com/forum/viewtopic.php?t=9795)
> > "Everything 1.5 will no longer match \ with the * wildcard. Use ** to match any character any number of times."

| 模式    | Unix Glob 含义                     | Everything 1.5 默认搜索含义                        | Everything 1.4 行为        | 差异                           |
| ------- | ---------------------------------- | -------------------------------------------------- | -------------------------- | ------------------------------ |
| `*`     | 匹配当前目录内任意字符（不含 `/`） | 匹配任意字符（**不含** `\`）                       | 匹配任意字符（**含** `\`） | ✅ 1.5 与 glob 一致             |
| `**`    | 递归匹配任意深度目录               | 匹配任意字符任意次（**含** `\`），自动启用路径匹配 | 同 `*`                     | ✅ 1.5 与 glob 一致             |
| `?`     | 匹配单个字符（不含 `/`）           | 匹配单个字符（**不含** `\`）                       | 同                         | ✅ 与 glob 一致（已验证）       |
| `[abc]` | 字符类                             | 默认不支持；`wildcards:` 修饰符下支持              | 同                         | ⚠️ 需 `wildcards:` 或 PCRE 回退 |
| `{a,b}` | 大括号展开                         | 不支持（`\|` 是 OR 运算符）                        | 同                         | ⚠️ 需展开为 `\|` OR             |

#### `*` 语义变更的高级设置

可通过 INI 设置 `wildcards_star_all=true` 恢复 Everything 1.4 行为（`*` 穿越 `\`）。默认为 `false`。
> 来源：[INI Settings — voidtools forum t=9994](https://www.voidtools.com/forum/viewtopic.php?t=9994)
> > "Set to 1 to match any character when using a wildcard *. Set to 0 to match any character (except \ or /) when using a wildcard * (default)"

### 2.2 Everything 可用的搜索修饰符

| 修饰符          | 功能                       | 对 glob 编译有用？                                            |
| --------------- | -------------------------- | ------------------------------------------------------------- |
| `ext:rs`        | 按扩展名过滤               | ✅ `*.rs` → `ext:rs`                                           |
| `path:src\`     | 限定路径前缀               | ✅ `src/**` → `path:src\`                                      |
| `parent:dir`    | 限定**直接**父目录         | ✅ `dir/*.rs` → `parent:dir ext:rs`                            |
| `regex:pattern` | PCRE 正则匹配              | ✅ 复杂模式的回退方案                                          |
| `\|` (OR)       | 多条件合并                 | ✅ `{a,b}` → `a \| b`                                          |
| `wfn:pattern`   | FindFirstFile 通配符       | ⚠️ 仅文件名级别                                                |
| `wildcards:`    | 启用 Everything 内容通配符 | ✅ 支持 `[set]`、`[!set]`、`#`、`\` 转义；覆盖默认文件名通配符 |

### 2.3 关键语义映射

> 因 Everything 1.5 的 `*`/`**`/`?` 与 Unix glob 语义一致，大部分模式可**直接透传**。
> 仅 `[abc]` 字符类和 `{a,b}` 大括号展开需要编译处理。

```
Unix Glob              → Everything 1.5 查询            备注
──────────────────────────────────────────────────────────────
*.rs                   → *.rs                           直接透传（* 不含 \）
src/**/*.rs            → src\**\*.rs                    直接透传（** 含 \，自动路径匹配）
test?.txt              → test?.txt                      直接透传（? 不含 \）
src/*.rs               → src\*.rs                       直接透传（\ 触发路径匹配，* 仅匹配单层）
{*.rs,*.toml}          → *.rs | *.toml                  需展开大括号 → OR
docs/**/*.md           → docs\**\*.md                   直接透传
**/config.json         → **\config.json                 直接透传（** 触发路径匹配）
[A-Z]*.rs              → wildcards:[A-Z]*.rs            使用 wildcards: 修饰符
                         或 regex:^[A-Z].*\.rs$          PCRE 回退
```

#### 路径匹配模式触发规则

以下条件之一会自动激活路径匹配（匹配完整路径而非仅文件名）：
1. 查询中包含 `\` 字符
2. 使用 `**` 通配符
3. 手动启用 Match Path 选项（SDK: `Everything3_SetSearchMatchPath`）

> 来源：[voidtools forum t=16915](https://www.voidtools.com/forum/viewtopic.php?t=16915) — NotNull 总结，void 确认

#### 尾部 `\` 的特殊行为

查询以 `\` 结尾时，由于没有文件名以 `\` 结尾，Everything 会自动追加 `**`：
```
dir\   →  dir\**   （匹配 dir 下所有文件/文件夹）
```
> 来源：void 在 [t=16915](https://www.voidtools.com/forum/viewtopic.php?t=16915) 中的解释

---

## 3. 现有 Rust Glob 库调研

### 3.1 可复用解析器/AST 库

#### `wax` — 最丰富的内部 AST

| 项目              | 详情                                                                                                                                                            |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **crates.io**     | [wax](https://crates.io/crates/wax)                                                                                                                             |
| **版本**          | 0.7.0                                                                                                                                                           |
| **最后更新**      | 2026-01-28 🟢                                                                                                                                                    |
| **License**       | MIT ✅                                                                                                                                                           |
| **下载量**        | 1,495,506                                                                                                                                                       |
| **暴露 AST**      | **部分** — `wax::query` 模块提供 `CapturingToken`、`Boundedness`/`Variance` 枚举；但内部 Token 树（`Token<'t, A>`、`LeafKind`/`BranchKind` 枚举）是 **private** |
| **内部 AST 结构** | `TokenTopology` = Leaf(`Literal`, `Separator`, `Wildcard(Any/ZeroOrMore/Tree)`, `Class`) / Branch(`Alternation`, `Concatenation`, `Repetition`)                 |
| **解析器**        | 基于 `nom`                                                                                                                                                      |
| **自述**          | "本质上是一个 transpiler: 解析 glob → 编译到 regex"                                                                                                             |
| **适用性**        | 解析器和 AST 最成熟，但需要 fork 或 vendor 来暴露 AST 供自定义编译目标                                                                                          |

#### `globset` — ripgrep 的 glob 引擎

| 项目           | 详情                                                                                                                     |
| -------------- | ------------------------------------------------------------------------------------------------------------------------ |
| **crates.io**  | [globset](https://crates.io/crates/globset)                                                                              |
| **License**    | Unlicense/MIT ✅                                                                                                          |
| **下载量**     | **150,699,748**（事实标准）                                                                                              |
| **暴露 AST**   | **否** — 内部 `Token` 枚举是 `pub(crate)`                                                                                |
| **暴露 regex** | `Glob::regex()` 返回编译后的正则字符串 ✅                                                                                 |
| **内部 Token** | `Literal(char)`, `Any`, `ZeroOrMore`, `RecursivePrefix`, `RecursiveSuffix`, `RecursiveZeroOrMore`, `Class`, `Alternates` |
| **适用性**     | Token 枚举简洁且完全对应我们的概念，但需 fork 才能访问。解析器 ~600 行可 vendor                                          |

#### `glob-match` — 纯匹配器

| 项目          | 详情                                              |
| ------------- | ------------------------------------------------- |
| **crates.io** | [glob-match](https://crates.io/crates/glob-match) |
| **下载量**    | 8,246,142                                         |
| **最后更新**  | 2023-02 (~3年前)                                  |
| **暴露 AST**  | **否** — 纯匹配器，无解析阶段，逐字符状态机       |
| **适用性**    | 无法复用于编译目标                                |

#### `glob` — 标准库风格

| 项目          | 详情                                  |
| ------------- | ------------------------------------- |
| **crates.io** | [glob](https://crates.io/crates/glob) |
| **最后更新**  | 2025-08                               |
| **暴露 AST**  | **否**                                |
| **适用性**    | 面向文件系统遍历，不可复用            |

#### `fast-glob` — oxc-project

| 项目          | 详情                                            |
| ------------- | ----------------------------------------------- |
| **crates.io** | [fast-glob](https://crates.io/crates/fast-glob) |
| **下载量**    | 871,550                                         |
| **最后更新**  | 2026-03 🟢                                       |
| **适用性**    | 未调查内部结构                                  |

### 3.2 Glob-to-Regex 转换库

#### `fnmatch-regex` — 直接 glob→regex

| 项目          | 详情                                                                             |
| ------------- | -------------------------------------------------------------------------------- |
| **crates.io** | [fnmatch-regex](https://crates.io/crates/fnmatch-regex)                          |
| **版本**      | 0.3.0                                                                            |
| **最后更新**  | 2026-02 🟢                                                                        |
| **License**   | BSD-2-Clause ✅                                                                   |
| **下载量**    | 127,047                                                                          |
| **功能**      | `glob_to_regex()` / `glob_to_regex_pattern()`                                    |
| **暴露 AST**  | **否** — 直接生成 regex 字符串                                                   |
| **适用性**    | 可作为 PCRE 回退的快捷方案：`glob_to_regex_pattern()` → Everything `regex:` 模式 |

#### 其他语言的 glob-to-regex 库

| 库               | 语言           | 下载量          | 适用性             |
| ---------------- | -------------- | --------------- | ------------------ |
| `glob-to-regexp` | JavaScript/npm | 被 webpack 使用 | 不直接可用         |
| `globre`         | Python         | —               | Apache Cocoon 风格 |
| `glob2regex`     | Python         | ≈0              | 微型库             |

### 3.3 库调研结论

| 判断维度                            | 结论                                                                                |
| ----------------------------------- | ----------------------------------------------------------------------------------- |
| 可直接使用的 glob→Everything 编译器 | **不存在**，任何语言都没有                                                          |
| 可复用的 glob AST                   | `wax`（丰富但 private）和 `globset`（简洁但 `pub(crate)`）均不公开暴露              |
| 最简方案                            | Everything 1.5 的 `*`/`**`/`?` 已与 glob 一致，无需复用解析器，~80 行轻量转换层即可 |
| glob→regex 是否有用                 | `fnmatch-regex` 或 `globset::Glob::regex()` 可获取 regex 字符串用于 PCRE 回退       |

---

## 4. Glob-to-Everything 现有实现调研

**结论：不存在任何现有实现。**

搜索范围：
- crates.io（关键词：everything glob, everything wildcard, everything search syntax）
- GitHub（所有语言）
- npm、PyPI
- 通用 web 搜索

没有任何库提供 glob 模式到 Everything 搜索语法的转换功能。需要自写轻量转换层。

---

## 5. 推荐实现方案：轻量转换层

> **关键变化**：由于 Everything 1.5 的 `*`/`**`/`?` 与 Unix glob 语义一致，不再需要完整的 AST 编译器。
> 仅需处理两类不支持的语法：`[abc]` 字符类和 `{a,b}` 大括号展开，以及 `/` → `\` 路径分隔符转换。

### 5.1 方案选型

| 方案                                   | 描述                                           | 代码量  | 依赖          | 推荐       |
| -------------------------------------- | ---------------------------------------------- | ------- | ------------- | ---------- |
| A: 轻量预处理 + 透传                   | `/`→`\` 转换 + `{a,b}` 展开 + `[abc]` 检测回退 | ~80 行  | 无            | ✅ **推荐** |
| B: 自写完整 AST 编译器                 | 从零实现 glob 解析 + Everything 语法生成       | ~240 行 | 无            | ⚠️ 过度设计 |
| C: 使用 fnmatch-regex + 全量 PCRE 回退 | 所有 glob 模式直接转 regex                     | ~30 行  | fnmatch-regex | ⚠️ 性能次优 |

### 5.2 推荐方案 A：轻量预处理 + 透传

**理由**：
- Everything 1.5 的 `*`/`**`/`?` 已与 Unix glob 语义一致，大部分模式不需要任何转换
- 仅需处理三件事：① `/` → `\` 路径分隔符 ② `{a,b}` 大括号展开 ③ `[abc]` 字符类检测
- ~80 行代码，零依赖，逻辑简单

### 5.3 转换规则

```
┌──────────────┐    ┌──────────────────────┐
│  glob 字符串  │ →  │  Everything 查询       │
│  "src/**/*.rs"│    │  "src\\**\\*.rs"       │
└──────────────┘    └──────────────────────┘
      预处理 (~80行)
```

| 转换步骤                  | 示例                                    |
| ------------------------- | --------------------------------------- |
| 1. `/` → `\`              | `src/**/*.rs` → `src\**\*.rs`           |
| 2. `{a,b}` → `a \| b`     | `{*.rs,*.toml}` → `*.rs \| *.toml`      |
| 3. `[abc]` → `wildcards:` | `[A-Z]*.rs` → `wildcards:[A-Z]*.rs`     |
| 4. 其余直接透传           | `test?.txt` → `test?.txt`（语义已一致） |

#### 编译规则（基于透传优先）

| Glob 模式      | Everything 1.5 查询   | 策略                  |
| -------------- | --------------------- | --------------------- |
| `*.ext`        | `*.ext`               | 直接透传 ✅            |
| `dir/*`        | `dir\*`               | 透传 + `/`→`\` ✅      |
| `dir/**`       | `dir\**`              | 透传 + `/`→`\` ✅      |
| `dir/**/*.ext` | `dir\**\*.ext`        | 透传 + `/`→`\` ✅      |
| `**/name`      | `**\name`             | 透传 + `/`→`\` ✅      |
| `{*.a,*.b}`    | `*.a \| *.b`          | 大括号展开 ✅          |
| `dir/*.ext`    | `dir\*.ext`           | 透传 + `/`→`\` ✅      |
| `test?.txt`    | `test?.txt`           | 直接透传 ✅            |
| `[A-Z]*`       | `wildcards:[A-Z]*`    | `wildcards:` 修饰符 ✅ |
| `[A-Z]*.rs`    | `wildcards:[A-Z]*.rs` | `wildcards:` 修饰符 ✅ |

> **注意**：`wildcards:` 修饰符下 `?` 会匹配 `\` 和 `/`，与默认模式行为不同。
> 如果 `[abc]` 与 `?` 混用，可能需要 PCRE 回退（`regex:`）。

#### 回退策略

```
1. 检查是否包含 [class] → 使用 wildcards: 修饰符
2. 检查是否包含 {a,b} → 展开为 | OR
3. 替换 / → \
4. 其余直接透传
5. 如果 wildcards: 下 ? 语义冲突 → PCRE regex 回退
```

### 5.4 伪实现示例

```rust
fn glob_to_everything(glob: &str) -> String {
    // 1. 检查是否包含字符类 [...]
    let has_char_class = contains_char_class(glob);

    // 2. 展开大括号 {a,b} → 多个模式用 | 连接
    let patterns = expand_braces(glob);

    let converted: Vec<String> = patterns.iter().map(|p| {
        // 3. 替换路径分隔符 / → \
        let q = p.replace('/', "\\");

        // 4. 如果有字符类，添加 wildcards: 前缀
        if has_char_class {
            format!("wildcards:{}", q)
        } else {
            q
        }
    }).collect();

    // 5. 多模式用 | 连接
    converted.join(" | ")
}
```

---

## 6. 性能分析

### 6.1 编译开销

| 操作                          | 预估耗时      | 备注                               |
| ----------------------------- | ------------- | ---------------------------------- |
| `/` → `\` 替换 + `{a,b}` 展开 | ~50-200ns     | 字符串遍历 + 替换，无 AST 解析开销 |
| `[abc]` 检测 + 前缀添加       | ~20-50ns      | 简单字符扫描                       |
| **总计**                      | **~70-250ns** | 远小于 IPC 往返 (1-10ms)           |

### 6.2 与 IPC 开销的对比

```
glob 转换:    ~~  (~250ns)
IPC 往返:     ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~  (~5ms)

转换开销占比: < 0.005%
```

glob 转换是一次性操作（转换后直接传入 `set_text()`），相对于 Everything IPC 搜索的毫秒级延迟完全可忽略。

### 6.3 方案 C（全量 PCRE）的性能劣势

直接使用 `regex:` 模式会绕过 Everything 的索引优化。例如：

- `ext:rs` — Everything 直接查扩展名索引，O(1) 级别
- `regex:\.rs$` — Everything 需对全部文件名做正则匹配，O(N) 级别

因此 Native 编译优先的策略不仅更简洁，也能让 Everything 充分利用索引。

---

## 7. 风险与待验证项

### 7.1 已验证的功能（GUI 测试 + 官方文档确认）

| 功能               | 验证结果                                                                    | 来源                                                                                   |
| ------------------ | --------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `*` 不穿越 `\`     | ✅ **已验证** — Everything 1.5 的 `*` 不匹配 `\`                             | [void 官方帖 t=9795](https://www.voidtools.com/forum/viewtopic.php?t=9795) + GUI 测试  |
| `**` 穿越 `\`      | ✅ **已验证** — `**` 匹配任意字符含 `\`，自动启用路径匹配                    | 同上 + [t=16915](https://www.voidtools.com/forum/viewtopic.php?t=16915)                |
| `?` 不匹配 `\`     | ✅ **已验证** — 默认文件名通配符下 `?` 不含 `\`                              | [INI Settings t=9994](https://www.voidtools.com/forum/viewtopic.php?t=9994) + GUI 测试 |
| `\\` 无通配符含义  | ✅ **已验证** — `\` 仅作路径分隔符，不是通配符                               | [t=16915](https://www.voidtools.com/forum/viewtopic.php?t=16915) + GUI 测试            |
| `[abc]` 默认不支持 | ✅ **已验证** — 默认搜索仅支持 `*` 和 `?`；`wildcards:` 修饰符下支持 `[set]` | [Search Modifiers t=10860](https://www.voidtools.com/forum/viewtopic.php?t=10860)      |
| `{a,b}` 不支持     | ✅ **已验证** — 无大括号展开；用 `\|` OR 运算符替代                          | 官方搜索文档 + GUI 测试                                                                |

### 7.2 仍需验证的细节

| 功能                        | 验证方法                                                | 风险                                   |
| --------------------------- | ------------------------------------------------------- | -------------------------------------- |
| `parent:dir` 修饰符         | 搜索 `parent:src ext:rs` 确认只返回 `src/` 直接子文件   | 低 — 可用 `dir\*` 直接透传替代         |
| `wildcards:` + `?` 混合行为 | 测试 `wildcards:[A-Z]?` 确认 `?` 在此模式下是否匹配 `\` | 中 — 文档说 `wildcards:` 下 `?` 含 `\` |
| `regex:` 的 PCRE 版本       | 测试 `regex:(?i)` 等高级功能                            | 低                                     |
| `\|` OR 运算符              | 搜索 `ext:rs \| ext:toml` 确认语义正确                  | 低 — 有文档                            |
| 尾部 `\` 自动追加 `**`      | 搜索 `dir\` 确认等效 `dir\**`                           | 低 — void 在论坛中已解释               |

### 7.3 `*` 语义差异的历史背景（已解决）

> **此风险已消除。** Everything 1.5 的 `*` 不再穿越路径分隔符，与 Unix glob 行为一致。
>
> - Everything 1.4: `*` 匹配任意字符含 `\`（类似 Unix `**`）
> - Everything 1.5: `*` 匹配任意字符不含 `\`（与 Unix `*` 一致）
>
> 可通过高级设置 `wildcards_star_all=true` 恢复 1.4 行为，但默认下无需担心此差异。

### 7.4 `fnmatch-regex` 作为 PCRE 回退的可行性

`fnmatch-regex` crate（v0.3.0, BSD-2-Clause, 活跃维护）提供 `glob_to_regex_pattern()` 函数，可直接用于 PCRE 回退路径：

```rust
use fnmatch_regex::glob_to_regex_pattern;

// 当 Native 编译失败时
let regex_pattern = glob_to_regex_pattern("src/[A-Z]*.rs");
let everything_query = format!("regex:{}", regex_pattern);
```

优点：无需自写 glob→regex 转换逻辑。
缺点：引入一个额外依赖（但体积小、维护活跃）。

---

## 附录 A：Everything 1.5 搜索语法速查

```
修饰符:
  ext:rs           按扩展名
  path:dir\        路径前缀
  parent:dir       直接父目录
  regex:pattern    PCRE 正则
  wfn:pattern      FindFirstFile 通配符（仅文件名）
  wildcards:       启用内容通配符（覆盖默认文件名通配符，添加 [set]、#、\ 转义）
  case:            区分大小写
  nocase:          不区分大小写
  wholeword:       全词匹配

运算符:
  |                OR
  !                NOT
  <空格>           AND（默认）
  ""               精确短语

通配符（默认搜索 — 文件名通配符）:
  *                匹配任意字符（不含路径分隔符 \）
  **               匹配任意字符（含路径分隔符 \），自动启用路径匹配
  ?                匹配单个字符（不含路径分隔符 \）

通配符（wildcards: 修饰符 — 内容通配符）:
  *                匹配任意字符零次或多次
  ?                匹配单个字符（含 / 和 \）
  #                匹配单个数字 (0-9)
  [set]            匹配字符集（如 [a-z], [ABC]）
  [!set]           匹配不在字符集中的字符
  \                转义字符（C 风格，如 \x0D）

路径匹配触发:
  查询含 \         自动启用路径匹配
  使用 **          自动启用路径匹配
  尾部 \           自动追加 **（即 dir\ → dir\**）

排序:
  sort:name        按名称
  sort:size        按大小
  sort:dm          按修改日期
```

## 附录 B：实现优先级建议

| 阶段        | 实现内容                                         | 覆盖的 glob 模式            |
| ----------- | ------------------------------------------------ | --------------------------- |
| **Phase 1** | `/` → `\` 路径分隔符替换 + 直接透传              | `*`, `**`, `?` 所有基本模式 |
| **Phase 1** | `{a,b}` 大括号展开 → `a \| b`                    | 多模式选择                  |
| **Phase 2** | `[abc]` 检测 → 添加 `wildcards:` 修饰符前缀      | 字符类模式                  |
| **Phase 2** | `wildcards:` 下 `?` 语义冲突检测 → PCRE 回退     | `[A-Z]?.txt` 等混合模式     |
| **Phase 3** | 搜索修饰符优化（`ext:`, `path:` 等利用索引加速） | 高频模式的性能优化          |

---

*报告初稿：2026.03.25 | 修订：2026.03.26 — 根据 Everything 1.5 GUI 测试及 void 官方帖子确认的通配符语义更新文档*

*基于 crates.io、GitHub、npm、PyPI 搜索，以及 Everything SDK 文档、源码分析和 voidtools 论坛官方帖子交叉验证*
