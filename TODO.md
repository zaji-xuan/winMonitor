# winMonitor 交接文档

> 给接手的模型/开发者：**本文档假设你对本项目零上下文**。读完这一份就能接着开发。
>
> 最后更新：2026-12-19 · 对应 commit `655c34c`

---

## 1. 项目是什么

Windows 资源监控桌面应用（任务管理器的替代品），对标 [Argus](https://github.com/Ray-lea/Argus)。

- **技术栈**：Rust + [GPUI Kit](https://gpui-kit.com/) 1.0.0（原生 GPU 渲染，非 WebView）
- **仓库**：https://github.com/zaji-xuan/winMonitor
- **许可证**：Apache-2.0

### ⚠️ 许可证红线（必须遵守）

Argus 是 **AGPL-3.0-or-later**。复制它的代码会让 winMonitor 整体被传染成 AGPL，无法闭源。

**允许**：读它的公开架构文档，借鉴分层思路、采样策略、数据流设计。
**禁止**：复制/改写它的任何源码。

依赖只选 Apache-2.0 / MIT 的（`sysinfo`、`gpui-kit`、`windows-rs`、`serde`）。

---

## 2. 当前进度

### 已完成

| 里程碑 | commit | 内容 |
|---|---|---|
| M0 | `8787e8b` | 三层 crate 骨架、CI、`--probe` 诊断模式 |
| M1 第一批 | `655c34c` | 进程页三种视图（列表/进程树/应用）、搜索框、多列排序 |

**代码量**：1751 行 Rust，11 个文件。

**测试**：`cargo test --workspace` → **39 passed / 0 failed**
- `winmonitor-core` 4 个（采集）
- `winmonitor-view-logic` 35 个（排序/筛选/树/分组/格式化）

**质量门**：`cargo clippy --workspace --all-targets` 零警告，`cargo fmt --check` 干净。

### 已验证的真实运行结果（macOS 上跑的）

`--probe-modes 9` 轮转三种视图，646 进程：

```
mode=列表   processes=646 visible=646
mode=进程树 processes=646 visible=646
mode=应用   processes=646 visible=413   ← 646 进程聚成 413 组，证明分组真的在聚合
```

### ❌ 未验证（接手后请优先确认）

1. **CI 从没确认跑通过** — GitHub API 被限流 + `gh` 未登录，`windows-latest` job 是否绿过、exe 有没有产出，**至今未知**。第一件事先看 Actions。
2. **Windows 上从未实际运行过** — 包括 DX11 渲染能否正常出图、界面布局对不对。
3. **`x86_64-pc-windows-msvc` 交叉编译未验证通过** — 当时被缺失的 `llvm-rc` 挡住，装上 llvm 后只重跑了 ARM64 并通过。x64 目标没再试。

---

## 3. 架构

```
crates/winmonitor-core/         采集层：不可变快照 + 系统采集（依赖 sysinfo，跨平台）
crates/winmonitor-view-logic/   纯界面逻辑：排序/筛选/树/分组/格式化（不依赖 GPUI，不依赖 OS）
crates/winmonitor-app/          GPUI 视图 + 采样调度
```

### 数据流（不要改动这个形状）

```
独立采样线程(Collector) ──Arc<Snapshot>──> mpsc 通道 ──> 前台任务 ──> Entity<SnapshotStore>
                                                                              │
                                                              表格 delegate 按下标索引快照
```

设计约束：

1. 采集在**独立线程**，不占 UI 线程。
2. 快照产出后**不可变**，只以 `Arc` 共享。**不逐拍序列化、不逐行克隆**。
3. 表格 delegate 只存**下标**（`Vec<usize>` / `Vec<TreeEntry>`），不为每行复制数据。
4. 界面跟不上时**只保留最新一拍**，丢弃中间拍，不堆积。

### 为什么 view-logic 单独成 crate

它不依赖 GPUI 也不依赖 OS，所以**在任何平台上都能跑完整单元测试**。业务逻辑尽量往这层放——这是把"没有目标平台机器"的影响面压到最小的关键。

### 现有 API

**`winmonitor-core`**：
```rust
pub use collector::{Collector, CollectorError};
pub use snapshot::{ProcessRow, Snapshot, SystemTotals};
```

`ProcessRow` 字段（**数据地基已齐，缺的是操作层**）：
```rust
pid: u32,
parent_pid: Option<u32>,
name: String,
exe_path: Option<String>,      // 按应用分组的聚合键，权限不够时为 None
cpu_percent: f32,
memory_bytes: u64,
disk_read_bps: u64,            // 自上次刷新的增量换算，不是累计值
disk_write_bps: u64,
cpu_time_secs: f64,
thread_count: u32,
started_at_unix: u64,          // 进程操作前核验用，防 PID 复用
```

**`winmonitor-view-logic`**：
```rust
pub use grouping::{group_by_app, AppGroup};
pub use sort::{compare_rows, matches_filter, visible_indices, visible_rows,
              SortColumn, SortDirection, ViewOptions};
pub use tree::{subtree_indices, tree_entries, TreeEntry};
pub fn format_bytes(bytes: u64) -> String;
pub fn format_rate(bytes_per_sec: u64) -> String;
```

`subtree_indices` 已经写好但**还没有调用方**——结束进程树时用它收集目标集合。

---

## 4. Windows 开发环境

### 必装

| 组件 | 要求 |
|---|---|
| **Visual Studio 2022 Build Tools** | 勾选「使用 C++ 的桌面开发」工作负载（含 MSVC + Windows SDK） |
| **Rust** | ≥ **1.100**（`gpui-pre-macros` 用了 `str::trim_prefix`，低版本报 `E0658`）。**必须 msvc 工具链**，不能用 GNU |
| **CMake** | 要在 `PATH` 里，`cmake --version` 能跑 |
| **Node.js** | GPUI Kit 构建链需要 |

验证：`rustup show active-toolchain` 应显示 `msvc`。

### 着色器与 fxc.exe（重要）

`gpui_renderer_d3d11/build.rs` 在目标为 Windows 时要用 **Windows SDK 的 `fxc.exe`** 编译 8 个 HLSL 模块。

- 在 Windows 上：`find-msvc-tools` 按 **host 架构**找，SDK 路径形如 `bin\<ver>\<host>\fxc.exe`。x64 host 找 `x64`，ARM64 host 找 `arm64`（已确认 SDK 里有 arm64 版 fxc）。
- 找不到时用环境变量 `GPUI_FXC_PATH` 指定。
- **从非 Windows 交叉编译时**：`cargo check` 会写空占位 `.cso`——能过编译，但**产出的二进制建不出 D3D11 渲染器**。release 模式则直接 panic，除非设 `GPUI_SHADERS_DIR` 指向真 Windows 构建产出的 `.cso`。

**结论：渲染效果只能在真 Windows 上验证，没有捷径。**

### 交叉编译（如果还想从 macOS 检查）

```bash
rustup target add aarch64-pc-windows-msvc
export PATH="/opt/homebrew/opt/llvm/bin:$PATH"   # 必须，否则 gpui build.rs panic
cargo check -p winmonitor-app --target aarch64-pc-windows-msvc
```

不加 llvm 的 PATH 会报：
```
thread 'main' panicked at gpui-0.3.0/build.rs:46:
called `Result::unwrap()` on an `Err` value: NotAttempted("llvm-rc")
```

**这个报错与架构无关**——x64 目标挂在完全相同的位置。机制：`gpui/build.rs` 在 `target_os == "windows"` 时用 `embed_resource` 编译 `resources/windows/gpui.rc`，交叉编译找不到 Windows 资源编译器就 `unwrap()` 炸掉。真 Windows 上有 MSVC 的 `rc.exe`，不会遇到。

已验证：`aarch64-pc-windows-msvc` 三个 crate 全部 `cargo check` 通过。GPUI 全家桶（`gpui` / `gpui_platform_windows` / `gpui_renderer_d3d11`）源码里**没有 `target_arch = "aarch64"` 门禁**，只有 wasm32 的区分，ARM64 与 x64 走相同代码路径。

---

## 5. 验证工具：--probe

拿不到屏幕截图权限、或要无人值守验证时用。窗口正常打开渲染，每次 `render()` 把**渲染函数实际读到的数据**打到 stderr，打满 N 次后退出。

```bash
cargo run -p winmonitor-app -- --probe 10          # 固定当前视图
cargo run -p winmonitor-app -- --probe-modes 9     # 每次渲染轮转视图模式
```

**能证明**：采样线程 → 通道 → Entity → render 整条链路通，且数据是真实值。
**不能证明**：单元格真的画出来了、布局对不对、颜色好不好看——这些必须人眼看。

### ⚠️ render 计数 ≠ 采样拍数

GPUI 会因各种原因重绘，`render` 计数会**远超** `seq` 递增次数。
判断采样是否正常看 `seq` 递增和 `interval` 是否 ≈ 采样间隔（1000ms），**不要看 render 计数**。

前几次 render 常常是 `seq=0` 空数据（首拍还没到），属正常。

---

## 6. GPUI Kit API 坑（都是实际编译报错后定位的）

**GPUI Kit 文档滞后且有错，包名和 trait 位置都可能不对。写代码前先 grep 依赖源码：**

```bash
ls ~/.cargo/registry/src/*/gpui-component-*/src/    # 组件实现
ls ~/.cargo/registry/src/*/gpui-base-*/src/          # 基础 trait
```

### 6.1 `Entity::update` 不返回 `Result`

```rust
// ❌ no method named `is_err` found for unit type `()`
if store.update(cx, |s, cx| { s.apply(snap); cx.notify(); }).is_err() { break; }

// ✅ update 直接透传闭包返回值
let snapshot = store.update(cx, |s, cx| {
    s.apply(snap);
    cx.notify();
    s.snapshot.clone()      // 一次 update 拿到数据
});
```

机制：`Entity::update<R, C: AppContext>(&self, cx, update: impl FnOnce(&mut T, &mut Context<T>) -> R) -> R`。只有 `WeakEntity::update` 才返回 `Result`。

**推论**：前台任务不需要判断实体是否还在——任务句柄 `Task<()>` 由 View 持有，View 销毁即丢弃句柄、取消循环。

### 6.2 `cx.theme()` 需要显式导入 `ActiveTheme`

```rust
use gpui_kit::component::ActiveTheme;   // 否则 no method named `theme`
```

### 6.3 `Button::selected()` 在 `Selectable` trait 上，不在 Button 上

```rust
use gpui_kit::base::Selectable;   // 否则 private field, not a method
Button::new(id).label("x").outline().selected(true)
```

同理 `Disableable::disabled()`。这些 trait 在 `gpui-base/src/component_traits.rs`，通过 `gpui_kit::base::` 访问（`gpui_kit` 把 `gpui_base` 重导出为 `base`）。

### 6.4 Table API

```rust
use gpui_kit::component::table::{Column, ColumnSort, DataTable, TableDelegate, TableState};

let table = cx.new(|cx| TableState::new(MyDelegate::new(), window, cx).sortable(true));
Column::new("key", "显示名").width(220.).sortable().text_right()
DataTable::new(&self.table).bordered(true).stripe(true)
```

`TableDelegate` 必须实现：
- `columns_count(&self, &App) -> usize`
- `rows_count(&self, &App) -> usize`
- `column(&self, col_ix, &App) -> Column`
- `render_td(&mut self, row_ix, col_ix, &mut Window, &mut Context<TableState<Self>>) -> impl IntoElement`

可选：`cell_label`（无障碍朗读）、`perform_sort`、`render_empty`、`context_menu`。

**刷新数据**：改完 delegate 数据后必须 `state.refresh(cx)` **加** `cx.notify()`，否则表格不重排。`refresh` 只重算列分组，行数变化靠 `notify`。

**排序**：`perform_sort(col_ix, sort, window, cx)`，`ColumnSort::{Default, Ascending, Descending}`。`Default` 时回到默认排序，注意**保留当前搜索词**，别整个重置 options。

### 6.5 输入框

```rust
use gpui_kit::component::input::{Input, InputState};

let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索进程名"));
Input::new(&self.search).cleanable(true)
let current = self.search.read(cx).value().to_string();
```

`InputState::new(window, cx)` 需要 `window`——只能在有 window 的地方创建（如 `MonitorView::new(window, cx)`）。

### 6.6 事件回调用 `cx.listener`

```rust
Button::new(id).on_click(cx.listener(move |view, _, window, cx| {
    view.set_mode(candidate, cx);
}))
```

`on_click` 签名是 `Fn(&ClickEvent, &mut Window, &mut App)`，要访问 View 必须用 `cx.listener` 包一层。

### 6.7 前台任务句柄必须存进 View 字段

```rust
let task = cx.spawn(async move |_this, cx| {
    loop {
        cx.background_executor().timer(Duration::from_millis(1000)).await;
    }
});
self._sampler = task;   // 局部变量会被 drop 导致任务取消
```

### 6.8 入口

```rust
use gpui_kit::*;

fn main() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);   // 必须先 init
        open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| MonitorView::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
```

`with_assets(assets::Assets)` 不能省——没有它图标渲染为空白。

### 6.9 sysinfo 0.40 要点

- `System::new_all()` / `Networks::new_with_refreshed_list()` **返回 `Result`**。
- `process.disk_usage()` 给的是**自上次刷新以来**的字节数（`read_bytes` / `written_bytes`），正好用来算速率；`total_*` 是累计值。
- `process.exe()` 返回 `Option<&Path>`，权限不够时 `None`——分组用它做聚合键，拿不到退回进程名。
- `process.name()` 返回 `&OsStr`，用 `.to_string_lossy().into_owned()`。
- `process.tasks()` 返回 `Option<&HashSet<Pid>>`，用 `map_or(0, ...)`。
- 首次采样的速率字段必须是 0（没有上一拍做差分），间隔过短时也要归零，避免除出尖峰。

---

## 7. 下一步任务

完整计划见 [`docs/plans/argus-parity.md`](docs/plans/argus-parity.md)（含 M1–M13 全部里程碑与估算）。

> ⚠️ 计划书「当前状态」一节**已过时**：还写着「按应用分组 ❌、进程树 ❌、搜索 ❌」，实际这三个都做完了。接手时顺手改掉。

### 优先级 0：先确认基线（接手第一件事）

1. 看 GitHub Actions，确认 CI 绿、`winmonitor.exe` 能产出。
2. 在 Windows 上 `cargo build --release`，确认编译过。
3. 跑 `winmonitor.exe --probe-modes 9`，确认能出真实数据。
4. **人眼看一眼界面**——表格出行、表头排序、顶栏每秒跳。

### 优先级 1：M1 剩余（进程页完整化）

计划里要建但**还没建**的文件：

| 文件 | 内容 | Windows 专属 | 备注 |
|---|---|---|---|
| `core/src/identity.rs` | `ProcessIdentity { pid, started_at_unix }` | ❌ 纯逻辑 | **所有进程操作前必须核验，防 PID 复用** |
| `core/src/actions.rs` | 结束进程、优先级、CPU 亲和性、效率模式 | ✅ | `#[cfg(windows)]` |
| `core/src/inspect.rs` | 句柄/模块/线程枚举 | ✅ | `#[cfg(windows)]` |
| `view-logic/src/columns.rs` | 列定义与可见性 | ❌ | |
| `app/src/process_detail.rs` | 进程检查面板 | ❌ | |
| `app/src/overview_band.rs` | 概况带（5 张卡片 + 曲线） | ❌ | 现在只有纯文本顶栏 |

还缺的功能：
- **结束进程 / 结束进程树** —— `subtree_indices` 已就绪，缺调用方和操作实现
- **多选批量结束**
- **调整优先级 / CPU 核心**
- **资源泄漏提示**
- **Ctrl+F 聚焦搜索框**（搜索框已有，缺快捷键绑定）
- **右键菜单**

### M1 验收标准

- `--probe` 能打出生效的优先级修改
- 结束进程树对目标及其子进程全部生效
- **PID 复用场景下操作被拒绝**（`ProcessIdentity` 核验起作用）

### 之后

M2 性能页（CPU 每核心/内存明细/磁盘/网络/GPU + 曲线）→ M3 服务页+启动页 → M4 连接页 → M5 历史页。
做完 M1–M5 已是可替代任务管理器的完整产品。

M9（内核驱动：CPU 温度/功耗/SMART）、M10（特权服务）、M12（更新+签名）是**阻塞项**，需证书成本，建议自用先砍。

---

## 8. 工作纪律

### 每次提交前全绿

```bash
cargo fmt --all
cargo clippy --workspace --all-targets    # 目标：零警告
cargo test --workspace
```

### 提交纪律

- 改完代码**本地跑通再汇报**，汇报里给真实工具输出（测试数、probe 输出、diff stat）。
- 提交前先 `git status --short` 确认范围。
- **用户确认后才 `git push`**。
- 汇报时明确区分「已验证（附真实输出）」和「未验证（需用户确认）」。

### 性能注意

当前实现每秒全量 `refresh_all()` 扫所有进程，debug 构建下 app 自身曾占 40.6% CPU / 96.6 MB。
release 会好很多，但**采样开销后续要优化**。Argus 的做法（见其架构文档）是实测三条路径选最省：
轻量名单 + 逐进程缓存句柄等。**不要照抄代码，只借鉴思路。**

### profile 配置

`Cargo.toml` 的 `[profile.dev.package]` 优化了框架依赖（`gpui` / `gpui_platform` / `gpui-component` / `gpui-kit` / `gpui-kit-assets` / `taffy` / `ttf-parser` 都 `opt-level = 3`），应用自身保持 debug 便于断点。

**包名必须和 `Cargo.lock` 里的真实包名一致**，写错只 warning 然后静默不生效。GPUI Kit 官方文档写的是 `gpui-pre` / `gpui-pre-platform` / `rustybuzz`，**实际解析出来是 `gpui` / `gpui_platform`，没有 `rustybuzz`**。用 `grep -A1 'name = "gpui' Cargo.lock` 核对。

---

## 9. 已知环境事实

- 开发机原本是 macOS（Apple M5，16 GB），已放弃虚拟机路线，改为在真 Windows 上继续。
- macOS 侧装过 `llvm`（为交叉编译提供 `llvm-rc`，1.6 GB）和两个 Rust 交叉 target（`aarch64-pc-windows-msvc`、`x86_64-pc-windows-msvc`），Windows 上用不上，可清理。
- macOS 上没有屏幕录制权限，无法自行截图验证 UI——这是 `--probe` 存在的原因之一。
