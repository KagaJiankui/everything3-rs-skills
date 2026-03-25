# 性能研究报告：jieba-rs 优化启示与 everything-mcp-rs 性能分析

## 目录

1. [jieba-rs 性能优化措施](#1-jieba-rs-性能优化措施)
2. [当前仓库性能缺陷与优化机会](#2-当前仓库性能缺陷与优化机会)
3. [Everything 后端 vs Rust 实现：职责边界分析](#3-everything-后端-vs-rust-实现职责边界分析)
4. [优化路线图建议](#4-优化路线图建议)
5. [FFI 行为冒烟测试结果](#5-ffi-行为冒烟测试结果)
6. [DLL FFI vs 纯 Rust IPC：IbEverythingLib 对比研究](#6-dll-ffi-vs-纯-rust-ipcibeeverythinglib-对比研究)

---

## 1. jieba-rs 性能优化措施

jieba-rs 从最初的纯 Python jieba 移植，经过多轮优化，最终达到比 cppjieba（C++ 实现）快 33% 的性能。以下是其采用的关键优化策略：

### 1.1 正则表达式优化：Captures → Matches

**问题**：原始代码使用 `re.Captures` 提取中文/英文 token，每次匹配都要构建完整的捕获组对象。

**优化**：改为使用 `re.Matches`（仅返回匹配位置），避免不必要的捕获组开销。

**适用场景**：当只需要匹配文本而不需要子组时，`Matches` 比 `Captures` 快显著。

### 1.2 Viterbi 算法路径重建优化

**问题**：原始 HMM Viterbi 实现中，每一步都复制整条路径（`path.clone()`），导致 O(n²) 的内存分配。

**优化**：
- 改用 `prev` 矩阵记录前驱状态，最后一次性回溯重建路径
- 消除了循环内的 Vec 克隆操作
- 时间复杂度从 O(n²) 降到 O(n)

**代码模式**：
```rust
// Before: O(n²) path copying
for obs in observations {
    new_path = old_path.clone(); // 每步都克隆
    new_path.push(state);
}

// After: O(n) prev matrix
let mut prev = vec![vec![0u8; obs_len]; num_states];
// ... forward pass records prev[state][t] = best_prev_state
// ... backward pass reconstructs path once
```

### 1.3 内存分配外移 & Vec 复用

**问题**：在循环内部频繁创建和销毁 Vec，触发大量堆分配。

**优化**：
- 将 Vec 分配移到循环外部
- 使用 `vec.resize()` 而非重新创建，复用已分配内存
- 使用 `Vec::with_capacity()` 预分配

**代码模式**：
```rust
// Before
for chunk in chunks {
    let mut buf = Vec::new(); // 每次分配
    process(chunk, &mut buf);
}

// After
let mut buf = Vec::with_capacity(estimated_size);
for chunk in chunks {
    buf.clear(); // 或 buf.resize(new_len, default)
    process(chunk, &mut buf);
}
```

### 1.4 数据结构升级：HashMap → 双数组 Trie（cedarwood）

**问题**：原始实现使用 `HashMap<String, f64>` 存储词典，前缀查找需遍历所有 key。

**优化**：采用 cedarwood crate（基于 cedar 的双数组 Trie）：
- 前缀查找 `common_prefix_search` 是 O(key_length) 而非 O(dict_size)
- 内存布局紧凑，cache-friendly
- 一次构建、多次查询的典型场景

**性能提升**：这是 jieba-rs 最大的单项优化，将分词速度提升了数倍。

### 1.5 哈希替换：std HashMap → FxHashMap

**问题**：标准库 HashMap 使用 SipHash（抗 DoS 但较慢）。

**优化**：使用 `rustc-hash` crate 提供的 `FxHashMap`（基于 FxHash）：
- 对小 key（整数、短字符串）快 2-3 倍
- 适用于无需抗碰撞攻击的内部场景

### 1.6 HMM 上下文复用：thread_local 缓冲区

**问题**：每次调用 HMM 分词都创建新的 DP 矩阵和缓冲区。

**优化**：使用 `thread_local!` 持有 `HmmContext`，包含可复用的概率矩阵、路径缓冲区等：
```rust
thread_local! {
    static HMM_CONTEXT: RefCell<HmmContext> = RefCell::new(HmmContext::new());
}
```

### 1.7 DAG 优化：StaticSparseDAG

**问题**：每次分词构建完整的 DAG 图结构开销大。

**优化**：`StaticSparseDAG` 使用固定容量（capped at 12 edges per node），避免动态内存分配：
- 边列表用固定大小数组而非 Vec
- 节点数预分配为输入文本长度

### 1.8 编译期优化

- **phf（Perfect Hash Function）**：将静态映射表（如 HMM 状态转移概率）在编译期生成完美哈希
- **jieba-macros**：自定义 proc macro 在编译期解析 HMM 模型数据，避免运行时解析
- **include-flate**：编译期压缩词典数据，运行时解压，减小二进制体积

### 1.9 优化总结表

| 优化措施            | 类别     | 性能收益 | 复杂度 |
| ------------------- | -------- | -------- | ------ |
| Captures → Matches  | 算法     | 中       | 低     |
| Viterbi prev矩阵    | 算法     | 高       | 中     |
| Vec 复用/预分配     | 内存     | 高       | 低     |
| 双数组 Trie         | 数据结构 | 极高     | 中     |
| FxHashMap           | 数据结构 | 中       | 低     |
| thread_local 缓冲区 | 内存     | 中       | 低     |
| StaticSparseDAG     | 数据结构 | 中       | 中     |
| phf/proc-macro      | 编译期   | 低-中    | 中     |

---

## 2. 当前仓库性能缺陷与优化机会

### 2.1 🔴 严重：字符串属性获取的双重 FFI 调用

**位置**：`src/search.rs` — `get_path()`, `get_name()`, `get_extension()`

**问题**：每次获取一个字符串属性，都要调用 **两次** FFI：

```rust
// 第一次调用：获取长度
let len = Everything3_GetResultStringW(result_list, index, prop_id, ptr::null_mut(), 0);
// 分配缓冲区
let mut buf = vec![0u16; len as usize];
// 第二次调用：获取数据
Everything3_GetResultStringW(result_list, index, prop_id, buf.as_mut_ptr(), len);
```

**影响**：在缓存写入场景中（`write_result_items`），对每个搜索结果调用 `get_path()`，若有 100 万结果，就是 **200 万次 FFI 调用**。

**可借鉴的 jieba-rs 方案**：Vec 复用（1.3）

**优化方案**：
1. 维护一个可复用的 `Vec<u16>` 缓冲区，避免每次分配
2. 预分配合理大小（如 MAX_PATH = 260），用 `resize()` 扩展
3. 考虑是否可以用足够大的固定缓冲区一次调用完成

```rust
struct StringBuffer {
    buf: Vec<u16>,
}

impl StringBuffer {
    fn get_string(&mut self, result_list: *mut c_void, index: u32, prop_id: u32) -> String {
        let len = unsafe { Everything3_GetResultStringW(..., ptr::null_mut(), 0) };
        self.buf.resize(len as usize, 0);
        unsafe { Everything3_GetResultStringW(..., self.buf.as_mut_ptr(), len) };
        String::from_utf16_lossy(&self.buf[..len as usize - 1])
    }
}
```

### 2.2 🔴 严重：`string_to_wide()` 每次调用都分配新 Vec

**位置**：`src/ffi/bindings.rs` — `string_to_wide()`，被 7 处调用

**问题**：
```rust
pub fn string_to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
```
每次调用都产生一次堆分配。在热路径上（如多次配置 SearchState 属性、批量查询文件属性），这些分配累积可观。

**可借鉴的 jieba-rs 方案**：Vec 复用（1.3）、thread_local 缓冲区（1.6）

**优化方案**：
```rust
thread_local! {
    static WIDE_BUF: RefCell<Vec<u16>> = RefCell::new(Vec::with_capacity(256));
}

pub fn with_wide_string<R>(s: &str, f: impl FnOnce(*const u16) -> R) -> R {
    WIDE_BUF.with(|buf| {
        let mut buf = buf.borrow_mut();
        buf.clear();
        buf.extend(s.encode_utf16());
        buf.push(0);
        f(buf.as_ptr())
    })
}
```

### 2.3 🟡 中等：ResultIter 反复物化完整 ResultItem

**位置**：`src/search.rs` — `ResultIter::next()`

**问题**：
```rust
fn next(&mut self) -> Option<Self::Item> {
    // ...
    let path = self.result_list.get_path(self.current_index)?;
    Some(ResultItem {
        index: self.current_index,
        path: path.clone(), // String 克隆
    })
}
```
每次迭代都：
1. 调用 `get_path()`（双重 FFI + 分配）
2. 克隆路径字符串到 `ResultItem`

在仅需要部分字段的场景下，这是纯粹的浪费。

**可借鉴的 jieba-rs 方案**：惰性求值、按需访问

**优化方案**：提供零拷贝索引迭代器，让调用方按需获取属性：
```rust
// 轻量级索引迭代器
pub struct ResultIndexIter<'a> {
    result_list: &'a ResultList,
    range: Range<u32>,
}

impl<'a> Iterator for ResultIndexIter<'a> {
    type Item = ResultRef<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.range.next().map(|i| ResultRef { result_list: self.result_list, index: i })
    }
}

pub struct ResultRef<'a> {
    result_list: &'a ResultList,
    index: u32,
}

impl<'a> ResultRef<'a> {
    pub fn path(&self) -> Option<String> { self.result_list.get_path(self.index) }
    pub fn name(&self) -> Option<String> { self.result_list.get_name(self.index) }
    // 按需调用，不提前物化
}
```

### 2.4 🟡 中等：缓存写入的 I/O 模式

**位置**：`src/cache.rs` — `write_result_items()`

**问题**：
- 虽然使用了 `BufWriter`（好），但每行格式化仍使用 `writeln!` 宏，产生单独的格式化 + 写入调用
- 每个结果项都独立调用 `get_path()`、`get_name()`（触发 2.1 的双重 FFI 问题）
- `format_size()` 每次调用分配新 String

**优化方案**：
1. 复用 `String` 缓冲区进行格式化
2. 批量预取结果属性（如果 SDK 支持）
3. 使用 `write!` 到复用的 `String` 缓冲区，然后一次性写入 BufWriter

### 2.5 🟡 中等：缺少 Cargo.toml release 优化配置

**位置**：`Cargo.toml`

**问题**：当前缺少 `[profile.release]` 配置，使用默认的 opt-level=3 但无 LTO。

**优化方案**：
```toml
[profile.release]
lto = "thin"           # 跨 crate 优化，对 FFI 绑定尤其有效
codegen-units = 1       # 单代码生成单元，允许更多优化
strip = true            # 减小二进制体积
```

**预期收益**：对于 FFI 密集型应用，LTO 可以内联 FFI wrapper 函数，减少调用开销。

### 2.6 🟢 轻微：连接字符串硬编码

**位置**：`src/client.rs` — `connect()`

**问题**：
```rust
let instances = vec!["1.5a", ""];
for instance in instances {
    let wide = string_to_wide(instance); // 每次重新编码
    // ...
}
```
连接字符串在编译期即可确定，无需运行时编码。

**优化方案**：使用 `const` 宽字符串或 `lazy_static`/`once_cell`。

### 2.7 缺陷总结表

| 缺陷                    | 严重度 | 影响倍数         | 优化难度 | jieba-rs 对应优化   |
| ----------------------- | ------ | ---------------- | -------- | ------------------- |
| string_to_wide 每次分配 | 🔴 严重 | 7 处热路径       | 低       | thread_local 缓冲区 |
| 双重 FFI 获取字符串     | 🔴 严重 | N×2 FFI 调用     | 低       | Vec 复用            |
| ResultIter 完整物化     | 🟡 中等 | 每项 1 分配+克隆 | 中       | 惰性求值            |
| 缺少 release profile    | 🟡 中等 | 全局 5-15%       | 极低     | —                   |
| 缓存写入 I/O            | 🟡 中等 | 大结果集时累积   | 低       | 缓冲区复用          |
| 连接字符串硬编码        | 🟢 轻微 | 仅连接时         | 极低     | 编译期计算          |

---

## 3. Everything 后端 vs Rust 实现：职责边界分析

### 3.1 Everything 后端决定的部分（不可通过 Rust 优化）

| 功能                | 说明                                     | 对性能的影响            |
| ------------------- | ---------------------------------------- | ----------------------- |
| **搜索引擎核心**    | 文件索引的构建、更新、查询算法           | 搜索速度的根本上限      |
| **IPC 管道通信**    | Client ↔ Everything 服务的通信协议和延迟 | 每次 FFI 调用的固有延迟 |
| **数据库加载**      | `is_db_loaded()` — 数据库是否就绪        | 首次查询的等待时间      |
| **结果排序**        | `Everything3_Sort()` — 服务端排序        | 排序速度由后端决定      |
| **属性存储**        | 文件大小、日期、属性等的获取             | 单次属性查询的延迟      |
| **正则/通配符引擎** | 搜索表达式的解析和执行                   | 复杂查询的执行时间      |
| **结果总数**        | 搜索匹配的文件数量                       | 需要处理的数据量        |
| **IPC 实例管理**    | `Everything3_ConnectW` 的连接机制        | 连接建立的延迟          |

**关键洞察**：Everything 的搜索速度极快（通常 < 100ms 返回百万级结果），真正的性能瓶颈在于 **Rust 层如何高效地消费这些结果**。

### 3.2 Rust 实现决定的部分（可优化空间大）

| 功能               | 当前实现                        | 优化空间                               |
| ------------------ | ------------------------------- | -------------------------------------- |
| **FFI 调用模式**   | 双重调用获取字符串（长度+数据） | 高：缓冲区复用可减半调用次数的分配开销 |
| **字符串编码转换** | UTF-8 ↔ UTF-16 每次分配新内存   | 高：thread_local 缓冲区复用            |
| **结果遍历策略**   | 立即物化完整 ResultItem         | 中：惰性/按需访问                      |
| **磁盘缓存 I/O**   | BufWriter 逐行写入              | 中：批量格式化+写入                    |
| **属性请求配置**   | 默认请求 9 个属性               | 中：按需请求，减少不必要的属性         |
| **内存管理**       | 无显式缓冲区策略                | 高：贯穿所有层的缓冲区复用             |
| **编译优化**       | 默认 profile                    | 低：LTO + codegen-units=1              |

### 3.3 边界架构图

```
┌─────────────────────────────────────────────────┐
│                   用户代码                        │
├─────────────────────────────────────────────────┤
│           Rust 层（可优化区域）                     │
│  ┌───────────────────────────────────────────┐  │
│  │  ResultIter / ResultRef   ← 遍历策略       │  │
│  │  ResultCache             ← I/O 策略        │  │
│  │  SearchState             ← 属性配置        │  │
│  │  string_to_wide / wide_to_string ← 编码    │  │
│  │  EverythingClient        ← 连接管理        │  │
│  └───────────────────────────────────────────┘  │
│  ┌───────────────────────────────────────────┐  │
│  │  FFI Bindings            ← 调用模式        │  │
│  │  (raw unsafe calls)                       │  │
│  └────────────────┬──────────────────────────┘  │
├───────────────────┼─────────────────────────────┤
│  ══════ IPC 管道 ═╪════════════════════════════  │
├───────────────────┼─────────────────────────────┤
│  Everything 后端  │  （不可优化区域）              │
│  ┌────────────────┴──────────────────────────┐  │
│  │  搜索引擎 / 文件索引 / 属性存储 / 排序      │  │
│  └───────────────────────────────────────────┘  │
└─────────────────────────────────────────────────┘
```

### 3.4 性能瓶颈归属判定

| 场景                              | 瓶颈归属   | 分析                             |
| --------------------------------- | ---------- | -------------------------------- |
| 遍历 100 万结果的路径耗时 10s     | ⚠️ **Rust** | 200万次 FFI 调用 + 100万次堆分配 |
| 写入缓存文件耗时 30s              | ⚠️ **Rust** | 逐项取路径 + 逐行写入的低效模式  |
| `string_to_wide` 在批量操作中耗时 | ⚠️ **Rust** | 纯 Rust 层内存分配问题           |
| 搜索 100 万文件耗时 50ms          | ✅ 后端     | Everything 索引查询本身的时间    |
| 连接 Everything 实例耗时 100ms    | ✅ 后端     | IPC 建连延迟                     |
| 排序结果耗时 200ms                | ✅ 后端     | `Everything3_Sort` 在服务端执行  |
| 获取单个文件属性耗时 1ms          | 混合       | FFI 调用开销 + IPC 往返          |

---

## 4. 优化路线图建议

### Phase 1：低成本高收益（立即可做）

1. **引入可复用的宽字符缓冲区**
   - 修改 `string_to_wide` 为 `with_wide_string` 闭包模式
   - 或使用 `thread_local` Vec<u16> 缓冲区
   - 预计影响：消除 7 处调用点的重复分配

2. **引入可复用的结果字符串缓冲区**
   - `get_path()` / `get_name()` / `get_extension()` 共享缓冲区
   - 预计影响：大结果集遍历性能提升 40-60%

3. **添加 Cargo.toml release profile**
   - LTO + codegen-units=1
   - 预计影响：全局 5-15% 性能提升

### Phase 2：中等成本中等收益

4. **惰性 ResultRef 迭代器**
   - 替代当前的 ResultItem 物化模式
   - 保留旧 API 兼容性

5. **缓存写入优化**
   - 格式化缓冲区复用
   - 批量预取多个属性

### Phase 3：架构级优化（需评估）

6. **按需属性请求**
   - SearchState 默认请求 9 个属性，但多数场景只用 2-3 个
   - 需要评估 Everything SDK 对按需请求的支持程度

7. **并行结果处理**
   - 使用 rayon 并行遍历结果集（如果 SDK 线程安全）
   - 缓存写入可拆分为并行块

---

## 5. FFI 行为冒烟测试结果

> 测试文件：`tests/ffi_behavior_smoke.rs`
> 测试环境：Everything 1.5.0.1396（1.5 alpha），SDK v3
> 测试日期：2026-03-25
> 结果：**9/9 通过**

### 5.1 测试目的

当前 Rust 封装层的 `get_path()` / `get_name()` / `get_extension()` 均使用 **双重 FFI 调用模式**（bufsize=0 查长度 → 分配 Vec → 再次调用填充）。而 SDK 官方 C 示例使用 **单次调用 + 固定缓冲区** 模式。

冒烟测试验证：能否安全地从双重调用模式迁移到单次调用 + 缓冲区复用模式。

### 5.2 测试矩阵与结果

| #   | 测试名                                           | 验证内容                                                        | 结果   |
| --- | ------------------------------------------------ | --------------------------------------------------------------- | ------ |
| 0   | `smoke_00_connection_diagnostic`                 | 连接诊断 + `SetSearchViewportCount` 行为确认                    | ✅ PASS |
| 1   | `smoke_single_call_max_path_matches_two_call`    | 单次调用（MAX_PATH 缓冲区） vs 双重调用：全路径一致性           | ✅ PASS |
| 2   | `smoke_bufsize_zero_returns_correct_length`      | `bufsize=0` 返回值 == 实际长度 + 1（含 NULL）                   | ✅ PASS |
| 3   | `smoke_repeated_calls_are_stable`                | 同一 index 多次调用 `get_path/get_name/get_extension` 结果一致  | ✅ PASS |
| 4   | `smoke_reusable_buffer_produces_correct_results` | 可复用缓冲区策略（单次分配，resize 复用）结果正确               | ✅ PASS |
| 5   | `smoke_get_name_single_call_works`               | `GetResultNameW` 单次调用 vs 双重调用一致                       | ✅ PASS |
| 6   | `smoke_get_extension_small_buffer_works`         | `GetResultExtensionW` 用 64 字节小缓冲区即可                    | ✅ PASS |
| 7   | `smoke_truncation_detection_works`               | 10 字节极小缓冲区触发截断，`returned_len == bufsize-1` 检测可靠 | ✅ PASS |
| 8   | `smoke_bufsize_zero_consistent_across_apis`      | 三个 API（FullPathName/Name/Extension）的 bufsize=0 行为一致    | ✅ PASS |

### 5.3 关键结论

#### ✅ 单次调用模式可行

使用 `MAX_PATH`（260）固定缓冲区的单次调用，对工作区内所有 `.rs` 文件（11 个结果）的全路径返回值与双重调用完全一致。

#### ✅ 缓冲区复用策略可行

测试 4 验证了以下优化策略的正确性：
```rust
let mut buf: Vec<u16> = Vec::with_capacity(MAX_PATH);  // 仅分配一次
for i in 0..count {
    buf.resize(MAX_PATH, 0);
    let len = GetResultFullPathNameW(..., buf.as_mut_ptr(), MAX_PATH);
    if len == MAX_PATH - 1 {
        // 截断 → 回退到 bufsize=0 查长度再精确分配
    }
    // buf 在下一次迭代中被 resize 复用
}
```

#### ✅ 截断检测机制可靠

- `returned_len == bufsize - 1` 时表示截断（文档约定），实测完全可靠
- 可用于实现"乐观单次调用 + 悲观回退"策略

#### ✅ 三个 API 行为一致

`GetResultFullPathNameW`、`GetResultNameW`、`GetResultExtensionW` 在 `bufsize=0` 返回值语义和截断检测机制上完全一致，可用统一的缓冲区策略处理。

#### ✅ FFI 调用稳定

同一 index 连续调用 3 次 `get_path`、2 次 `get_name`、2 次 `get_extension`，结果完全一致，无 IPC 层抖动。

### 5.4 发现的未文档化行为

在测试过程中发现了一个导致测试全部 SKIP 的 SDK 行为异常：

**`Everything3_SetSearchViewportCount` 始终返回 FALSE (0)**

- SDK 1.5.0.1396 上该函数始终返回 `0`，但功能实际正常生效
- `Everything3_GetLastError()` 返回 `6`（非 SDK 错误码，为残留值）
- 官方 C 示例不检查该函数返回值；项目 bin 文件已用 `let _ =` 忽略
- 原测试代码使用 `.ok()?` 将 `Err` 转为 `None`，导致所有测试误报为 SKIP

**修复**：将 `setup_search()` 中的 `state.set_viewport_count(32).ok()?` 改为 `let _ = state.set_viewport_count(32)`。

> 详细记录见 `docs/undocumented_behaviors.md`

### 5.5 对优化路线图的验证影响

| 优化项（§2）                   | 冒烟测试验证          | 结论           |
| ------------------------------ | --------------------- | -------------- |
| 2.1 双重 FFI → 单次调用        | 测试 1, 5, 6          | ✅ 可安全迁移   |
| 2.1 截断回退策略               | 测试 7                | ✅ 检测机制可靠 |
| 2.2 string buffer 复用         | 测试 4                | ✅ 复用策略正确 |
| 2.3 惰性求值前提（API 稳定性） | 测试 3                | ✅ 按需调用安全 |
| 2.4 缓存写入批量策略           | 测试 4 (buffer reuse) | ✅ 基础设施就绪 |

---

## 附录：jieba-rs 优化措施与本项目适用性对照

| jieba-rs 优化        | 本项目适用性 | 适用场景                        |
| -------------------- | ------------ | ------------------------------- |
| 编译期计算           | ⚠️ 少量适用   | 连接字符串、常量宽字符          |
| FxHashMap            | ⚠️ 视情况     | 如果引入缓存 HashMap 则适用     |
| Vec 复用 + resize()  | ✅ 高度适用   | string_to_wide, get_path 缓冲区 |
| thread_local 缓冲区  | ✅ 高度适用   | 宽字符转换、FFI 字符串获取      |
| 惰性/按需计算        | ✅ 适用       | ResultIter 改为 ResultRef       |
| 双数组 Trie          | ❌ 不适用     | 无字典查找场景                  |
| prev矩阵替代路径复制 | ❌ 不适用     | 无 DP 算法场景                  |
| phf 完美哈希         | ❌ 不适用     | 无静态映射场景                  |

---

*报告生成时间：2026.03.25*

*基于 jieba-rs v0.8 源码分析、blog.paulme.ng 优化博文、everything-mcp-rs 全部源码审查*

---

## 6. DLL FFI vs 纯 Rust IPC：IbEverythingLib 对比研究

> 调研对象：[Chaoses-Ib/IbEverythingLib](https://github.com/Chaoses-Ib/IbEverythingLib)
> 调研日期：2026-03-25
> 对比方案：我们的 Everything3.dll FFI vs `everything-ipc` crate 的纯 Rust Named Pipe IPC

### 6.1 核心发现：两者底层完全相同

通过源码对比得到的关键事实：**我们的 DLL FFI（Everything3.c）内部本身就是 Named Pipe IPC 客户端**。`everything-ipc` 只是跳过了 DLL 中间层，直接用 Rust 重写了同一套 Named Pipe 协议。

```
┌─────────────────────────────────────────────────────────┐
│ 我们的方案（DLL FFI）                                     │
│  Rust FFI → Everything3.dll → Named Pipe → Everything.exe │
│             └─ C 代码: _everything3_write_pipe()          │
│             └─ CreateFileW("\\.\PIPE\Everything IPC")     │
│             └─ Overlapped I/O + WaitForMultipleObjects    │
└─────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────┐
│ everything-ipc 方案（纯 Rust IPC）                        │
│  Rust  → Named Pipe → Everything.exe                     │
│  └─ CreateFileW("\\.\PIPE\Everything IPC")               │
│  └─ Overlapped I/O + WaitForMultipleObjects              │
│  └─ 完全相同的 Message { code, size } 协议头              │
│  └─ 完全相同的 command codes (0-29)                       │
└─────────────────────────────────────────────────────────┘
```

### 6.2 逐维度对比

| 维度               | DLL FFI（我们的方案）                                                                           | 纯 Rust IPC（everything-ipc）                                            | 结论                                                                        |
| ------------------ | ----------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------- |
| **IPC 开销**       | Named Pipe + 1次 FFI 函数调用 (~ns)                                                             | Named Pipe 直连                                                          | **几乎相同**。FFI call overhead 是纳秒级，Pipe I/O 是毫秒级，FFI 开销可忽略 |
| **数据通路**       | `Rust → C ABI call → C IPC code → Pipe → Everything`                                            | `Rust → Rust IPC code → Pipe → Everything`                               | DLL 多一层函数调用，但 Pipe 延迟主导                                        |
| **连接建立**       | `CreateFileW` + 3个 `CreateEvent` + `InitializeCriticalSection`                                 | `CreateFileW` + 3个 `CreateEventW` + `Mutex::new()`                      | **相同**，几乎逐行对应                                                      |
| **Send 阻塞**      | `WriteFile + Overlapped + WaitForMultipleObjects`                                               | `WriteFile + Overlapped + WaitForMultipleObjects`                        | **完全相同的结构**                                                          |
| **Recv 流**        | 逐 64KB chunk `ReadFile + Overlapped`                                                           | 逐 64KB chunk `ReadFile + Overlapped`                                    | **相同** (CHUNK_SIZE = 65536)                                               |
| **线程安全**       | CRITICAL_SECTION (OS 原语)                                                                      | `Mutex<()>` (parking_lot/std)                                            | 同级，但 C 的 CS 在高竞争下略快                                             |
| **Pipe busy 重试** | `Sleep(10)` 阻塞重试 (goto retry)                                                               | `tokio::time::sleep(100ms)` async + timeout                              | IbEverythingLib 更灵活（async + 可配超时）                                  |
| **错误处理**       | `SetLastError` 全局线程状态                                                                     | Rust `Result<T, IpcError>` 类型安全                                      | Rust 方案更可靠，无 stale error 问题                                        |
| **API 完整度**     | **完整** — Search, Sort, PropertyRequest, Viewport, FindFirstFile, Journal 等全部 29 个 command | **极少** — 仅 `get_folder_size_from_filename` + `IpcWindow::get_version` | **DLL 方案远胜**，IPC crate 目前几乎无搜索能力                              |
| **部署**           | 需要 Everything3.dll (225KB)                                                                    | 无 DLL 依赖                                                              | IPC 方案更轻量                                                              |
| **SDK 版本跟进**   | 官方 C SDK，由 void (David Carpenter) 维护                                                      | 社区逆向/仿写                                                            | DLL 跟进更可靠                                                              |

### 6.3 IPC 协议细节对比

两者使用完全相同的 IPC 消息格式：

```c
// 消息头（8 字节，两边完全一致）
struct Message {
    code: u32,  // _EVERYTHING3_COMMAND_* 或 _EVERYTHING3_RESPONSE_*
    size: u32,  // 不含头部的数据长度
}
```

**Command 编码一致**：

| Code   | 命令                           | DLL 支持 | everything-ipc 支持 |
| ------ | ------------------------------ | -------- | ------------------- |
| 0      | GET_IPC_PIPE_VERSION           | ✅        | ❌                   |
| 1-4    | GET_MAJOR/MINOR/REVISION/BUILD | ✅        | ✅ (via IpcWindow)   |
| 5      | GET_TARGET_MACHINE             | ✅        | ❌                   |
| 6      | FIND_PROPERTY_FROM_NAME        | ✅        | ❌                   |
| 7      | **SEARCH**                     | ✅        | ❌                   |
| 8      | IS_DB_LOADED                   | ✅        | ❌                   |
| 9-13   | Property metadata              | ✅        | ❌                   |
| 14     | IS_RESULT_CHANGE               | ✅        | ❌                   |
| 15-17  | RUN_COUNT get/set/inc          | ✅        | ❌                   |
| **18** | **GET_FOLDER_SIZE**            | ✅        | ✅                   |
| 19-21  | File attrs / FindFirstFile     | ✅        | ❌                   |
| 22     | **GET_RESULTS**                | ✅        | ❌                   |
| 23     | SORT                           | ✅        | ❌                   |
| 24     | WAIT_FOR_RESULT_CHANGE         | ✅        | ❌                   |
| 25-27  | Property display metadata      | ✅        | ❌                   |
| 28-29  | Journal                        | ✅        | ❌                   |

**everything-ipc 仅实现了 30 个 command 中的 1 个**（GET_FOLDER_SIZE），版本信息通过另一条路径（`SendMessageW` 到 Everything 的 taskbar 窗口）获取。

### 6.4 Pipe 名称构造对比

```
// DLL SDK (Everything3.c)
\\.\PIPE\Everything IPC              // 默认实例
\\.\PIPE\Everything IPC (1.5a)       // 命名实例（URL encode ':'、'\\'）

// everything-ipc (pipe.rs)
\\.\PIPE\Everything IPC              // 默认实例
\\.\PIPE\Everything IPC( 1.5a)       // 命名实例（注意 '(' 后多了空格）
```

⚠️ **发现差异**：`everything-ipc` 的 `get_pipe_name()` 在括号后插入了一个多余的空格（`buf.push(' ' as u16)`），这可能导致与非标准实例名称的兼容性问题。DLL SDK 使用 URL escape 编码特殊字符。

### 6.5 C++ 版 "30% 更快" 声明分析

IbEverythingLib README 声称 `everything-cpp` "reduces query time by about 30%, blocking time only 40% of SDK"。分析：

1. **优化的序列化**：C++ 版可能优化了搜索请求的序列化（一次性写入而非逐字段），减少 Pipe write 次数
2. **更好的异步**：C++ 使用 `std::future`，官方 SDK 使用 `Sleep(10)` 阻塞轮询
3. **重要上下文**：这个 30% 是针对 **Everything 1.4 的旧 IPC SDK**（基于 `WM_COPYDATA` 窗口消息），**不是** Everything 3.0 SDK

我们使用的 Everything3 SDK（3.0.0.8）已经是 Named Pipe + Overlapped I/O，是最优 IPC 路径。1.4 SDK 的窗口消息 IPC 开销远大于 Named Pipe，因此 30% 的改进不适用于我们的场景。

### 6.6 everything-ipc 的 API 现状

```rust
// everything-ipc 目前仅暴露的全部 API
pub struct EverythingClient { ... }
impl EverythingClient {
    pub async fn new(instance_name, timeout) -> Result<Self, IpcError>  // 连接
    pub fn try_new(instance_name) -> Result<Self, IpcError>             // 同步连接
    pub fn shutdown(&self) -> Result<(), IpcError>                       // 关闭
    pub fn get_folder_size_from_filename(&self, f: &str) -> Result<u64>  // 仅此一个查询
}

pub struct IpcWindow { ... }
impl IpcWindow {
    pub fn from_current_thread() -> Option<Self>   // 发现 Everything 窗口
    pub fn get_version(&self) -> Version            // 获取版本（通过 WM_USER 消息）
}
```

**没有搜索功能**。没有 Search command、没有 GetResults、没有 property request、没有排序——全部是我们项目的核心需求。

### 6.7 everything-ipc 的错误处理优势

`everything-ipc` 的 `Result<T, IpcError>` 模式确实优于 DLL SDK 的 `SetLastError` 方式：

```rust
// everything-ipc 的类型安全错误（不会出现 stale error 问题）
#[derive(Error, Debug)]
pub enum IpcError {
    OutOfMemory,        PipeNotFound,       PipeBusy,
    Disconnected,       InvalidParameter,   BadRequest,
    Cancelled,          PropertyNotFound,   Server,
    InvalidCommand,     BadResponse,        InsufficientBuffer,
    Shutdown,           Io(#[from] io::Error),
}
```

我们已在 `error.rs` 中通过 `from_last_error_if_sdk()` 部分解决了 stale error 问题，但 `IpcError` 枚举比我们的 `ErrorCode` 更精细（区分了 `PipeBusy`/`Disconnected`/`BadResponse` 等 pipe 级错误）。

### 6.8 结论与决策

| 问题                          | 答案                                                                                                                                                                                             |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| IPC 开销更小？                | **否**。两者走完全相同的 Named Pipe 路径，FFI 层额外开销可忽略 (<1μs vs 1-10ms Pipe I/O)                                                                                                         |
| IPC 更可靠？                  | **部分是**。Rust 类型化 `Result<T, IpcError>` 比 `SetLastError` 更安全（我们已遇到 stale error 问题）。但 API 完整度太低无法使用                                                                 |
| 是否应迁移到 everything-ipc？ | **否**。该 crate 仅实现了 1 个 command，缺少全部搜索能力。要达到等价的 API 覆盖度需重写 ~2000 行协议代码                                                                                         |
| 可借鉴什么？                  | 1) `Result<T, IpcError>` 错误处理模式（我们已部分实现 `from_last_error_if_sdk()`）；2) async 连接重试逻辑（`tokio::time::sleep` + timeout vs `Sleep(10)` 阻塞轮询）；3) 更精细的 pipe 级错误区分 |

**最终决策：保持 DLL FFI 方案。** 底层 IPC 机制完全相同，DLL FFI 带来的额外开销可忽略，且官方 SDK 提供完整的 29 个 command 实现 + 持续维护。`everything-ipc` 当前的价值在于证明纯 Rust IPC 是可行的，但远未达到可用状态。

### 6.9 Rust Everything SDK 生态全景

调研中发现的所有 Rust crate（2026-03-25）：

| Crate                    | 版本   | SDK版本 | License          | 最后更新  | 下载量 | 备注                         |
| ------------------------ | ------ | ------- | ---------------- | --------- | ------ | ---------------------------- |
| `everything-rs`          | 0.1.10 | 1.4     | MIT/Apache-2.0 ✅ | 2024-03   | 9,132  | 高层封装                     |
| `everything-sdk`         | 0.0.6  | 1.4     | GPL-3.0 ⚠️        | 2024-09   | 7,270  | 类型安全，但 GPL             |
| `everything-ipc`         | 0.1.0  | **1.5** | MIT ✅            | 2025-07   | 637    | 纯 Rust IPC，仅 1 个 command |
| `everything-plugin`      | 0.4.1  | **1.5** | MIT ✅            | 2026-03 🟢 | 3,260  | 面向插件开发，非搜索         |
| `everything-sys-bindgen` | 0.1.5  | 1.4     | MIT/Apache-2.0 ✅ | 2023-05   | 8,044  | bindgen 生成                 |
| `everything-sdk-sys`     | 0.0.3  | 1.4     | GPL-3.0 ⚠️        | 2023-12   | 4,065  | 底层 FFI                     |
| `everything-sys`         | 0.1.4  | 1.4     | MIT ✅            | 2021-02 ❌ | 6,327  | 已不活跃                     |

**没有任何 crate 绑定了 `Everything3.h`**（我们使用的 SDK 3.0 C API）。所有 crate 基于 Everything 1.4 SDK（全局可变静态 IPC）或 1.5 的 IPC/插件方向。我们的项目是目前唯一的 Everything 3.0 SDK Rust 绑定。
