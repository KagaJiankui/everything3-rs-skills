# Everything3 SDK 未文档化行为记录

> 在开发和测试过程中发现的 Everything3 SDK 行为特征，这些行为与官方文档描述不一致或文档未涉及。
> SDK 版本：**1.5.0.1396**（Everything 1.5 alpha）

---

## 1. `Everything3_SetSearchViewportCount` 始终返回 FALSE

**发现日期**：2026-03-25

### 现象

`Everything3_SetSearchViewportCount(search_state, count)` 在 SDK 1.5.0.1396 上始终返回 `0`（FALSE），无论传入的参数是否合法。但该函数的功能实际正常生效——搜索结果的 viewport count 会被正确设置。

### 诊断数据

```
SetSearchViewportCount(32): ret=0, GetLastError=6 (0x00000006)
search: OK, count=11, viewport_count=11
```

- 返回值：`0`（FALSE），按文档定义为"失败"
- `Everything3_GetLastError()`：返回 `6`，不属于已知 SDK 错误码（SDK 错误码以 `0xE0000000` 开头）
- 实际行为：viewport count 设置成功，搜索正常返回结果

### 错误码 `6` 的来源

错误码 `6` 并非 `SetSearchViewportCount` 产生，而是线程局部存储中的残留值。在 `Everything3_ConnectW` 成功后立即调用 `Everything3_GetLastError()` 即已返回 `6`：

```
GetLastError after connect: 6 (0x00000006)
GetLastError after SearchState::new: 6 (0x00000006)
GetLastError after SetSearchViewportCount: 6 (0x00000006)   ← 值未变
```

推测 `6` 可能源自 `connect_with_instances` 尝试连接默认实例 `""` 失败时的副作用（该实例返回 `IpcPipeNotFound`），或者是 SDK 内部 Windows API 调用的残留。

### 官方 C 示例的处理方式

在 `everything-sdk/example/sdk3.test.c` Line 115 中，官方示例**不检查返回值**：

```c
Everything3_SetSearchViewportOffset(search_state, 10);
Everything3_SetSearchViewportCount(search_state, 3);   // 返回值被忽略

result_list = Everything3_Search(client, search_state);
```

### 对 Rust 包装层的影响

Rust 封装 `SearchState::set_viewport_count()` 将 `ret == 0` 视为错误并返回 `Err`。这导致使用 `.ok()?` 模式的调用者（如测试中的 `setup_search()`）会在此处提前退出，误报 "Everything not available"。

**已知规避方式**：项目的 bin 文件已使用 `let _ =` 忽略返回值：

```rust
// src/bin/basic_search.rs:149
let _ = search_state.set_viewport_count(initial_viewport);

// src/bin/advanced_search.rs:199
let _ = search_state.set_viewport_count(initial_viewport);
```

### 建议

1. **短期**：调用 `set_viewport_count` 时忽略返回值（`let _ =`），与官方 C 示例保持一致
2. **长期**：考虑在 Rust 封装层中将 `SetSearchViewportCount` 标记为"返回值不可信"的 API，或者仅在 `GetLastError` 返回以 `0xE0000000` 开头的 SDK 错误码时才报告失败

---

## 2. `Everything3_GetLastError` 不被 setter 函数重置

**发现日期**：2026-03-25

### 现象

调用 `Everything3_SetSearchViewportCount`、`Everything3_SetSearchMatchPath` 等 setter 函数后，`Everything3_GetLastError()` 的值不会被清除或更新。它保持上一次"真正失败"时设置的值。

### 诊断数据

```
SetSearchViewportCount(32):  ret=0, GetLastError=6
SetSearchMatchPath(1):       ret=1, GetLastError=6   ← 成功后仍然是 6
```

### 影响

不能通过 `result == 0 && GetLastError != 0` 来可靠判断一个 setter 调用是否真的失败。`GetLastError` 可能携带之前某次操作的残留错误码。

### 建议

在检查 setter 函数的错误时，应仅在 `GetLastError` 返回 SDK 特定错误码（`0xE0000000+`）时才认为是真正的错误：

```rust
fn is_sdk_error(code: u32) -> bool {
    code >= 0xE0000000
}
```
