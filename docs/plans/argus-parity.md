# winMonitor 功能对齐 Argus 的实施计划

> 目标：把 winMonitor 做成与 [Argus](https://github.com/Ray-lea/Argus) 功能面对齐的 Windows 资源监控应用。
> 约束：开发机是 macOS，**没有 Windows 机器**；Argus 是 AGPL-3.0-or-later，只能参考架构、不能复用代码。

## 当前状态

已完成（commit `8787e8b`）：

| 层 | 状态 |
|---|---|
| `winmonitor-core` | `Snapshot` / `ProcessRow` / `SystemTotals` + `Collector`（sysinfo 0.40），4 测试通过 |
| `winmonitor-view-logic` | 排序、筛选、单位换算，6 测试通过 |
| `winmonitor-app` | GPUI 窗口 + 顶栏读数 + 进程表 + 采样线程 + `--probe` 诊断 |
| CI | macOS 跑 fmt/clippy/test；windows-latest 编译出 exe |

已验证真实输出：`--probe` 打出 706 进程、13.1 GB/16.0 GB 内存、磁盘与网络速率随时间变化。

## 四个硬阻塞

这四项决定计划能否推进，必须先解决。

### 阻塞 1：没有 Windows 机器（最高优先级）

Argus 的功能里，下面这些**只能在 Windows 上开发调试**，`sysinfo` 覆盖不到，macOS 上连编译都过不了：

- ETW 网络会话（按进程统计网络流量）
- PDH 性能计数器（GPU 占用、CPU 每核心频率）
- `NtQuerySystemInformation`（句柄、线程、模块枚举）
- 文件占用查询（`NtQueryInformationFile` + 重启管理器）
- 服务与启动项（SCM API、注册表、计划任务）
- TCP/UDP 端点表（`GetExtendedTcpTable`）
- 进程操作（优先级、CPU 亲和性、效率模式、结束进程树）
- 托盘、全局热键、Mica 材质、任务栏监控
- 替换系统任务管理器

CI 的 windows-latest **只能验证"编译通过 + 单元测试通过"**，无法验证运行时行为（权限、驱动加载、UI 交互、性能）。

**必须解决**。方案见文末"待拍板"。

### 阻塞 2：内核驱动（CPU 温度 / 功耗 / 磁盘 SMART）

Argus 的差异化硬件读数靠 **PawnIO**（第三方签名驱动）+ 它自己适配的寄存器布局模块。

- 驱动必须**数字签名**才能在 Windows 加载（Attestation Signing 或 WHQL）
- 驱动签名需要 EV 代码签名证书
- Argus 的模块布局参考了 ZenStates-Core / LibreHardwareMonitor / GNR-SMU，这些项目有 GPL 血统，**不能照抄**

**建议 M9 之前不做**。MVP 用"未知"占位。

### 阻塞 3：特权服务

Argus 的"标准权限即可查看全部进程 + 需要管理员的操作交给特权服务"是一套完整的 Windows 服务：

- 服务安装/卸载（需要 UAC 提权）
- 命名管道或 RPC 通信 + 授权范围校验
- 生命周期管理（服务崩溃恢复、版本升级）

这是一个**独立的安全关键模块**（`argus-service`）。做错会有提权漏洞。

### 阻塞 4：代码签名

不签名的 exe 会被 SmartScreen 拦截，用户体验极差。

- SignPath 免费方案**仅限开源项目**
- EV 代码签名证书市场价约 ¥3000–8000/年
- Argus 自己也还在用未签署的正式版

## 功能面对照表

Argus 的 9 个页面 + 跨页面功能，以及 winMonitor 的现状：

| 功能 | Argus | winMonitor 现状 | 里程碑 |
|---|---|---|---|
| **进程页** | | | |
| 列表视图 | ✅ | ✅ 骨架 | M1 |
| 按应用分组 | ✅ | ❌ | M1 |
| 进程树 | ✅ | ❌ | M1 |
| 搜索（Ctrl+F） | ✅ | ❌ 逻辑层有筛选 | M1 |
| 多列排序 | ✅ | ✅ | M1 |
| 结束进程 / 结束进程树 | ✅ | ❌ | M1 |
| 多选批量结束 | ✅ | ❌ | M1 |
| 调整优先级 / CPU 核心 | ✅ | ❌ | M1 |
| 进程检查（句柄/模块/线程） | ✅ | ❌ | M1 |
| 资源泄漏提示 | ✅ | ❌ | M1 |
| 概况带（CPU/内存/磁盘/网络/GPU 卡片 + 曲线） | ✅ | 部分（纯文本顶栏） | M1 |
| **性能页** | | | |
| CPU 每核心曲线 | ✅ | ❌ | M2 |
| CPU 频率 / 温度 / 功耗 | ✅ | ❌ | M2（温度功耗需 M9） |
| 内存明细 | ✅ | ❌ | M2 |
| 磁盘详情 + SMART | ✅ | ❌ | M2（SMART 需 M9） |
| 网络速率曲线 | ✅ | ❌ | M2 |
| 显卡详情 | ✅ | ❌ | M2 |
| **服务页** | ✅ 启停/删除/改启动类型 | ❌ | M3 |
| **启动页** | ✅ 启用/禁用/删除 + 计划任务 | ❌ | M3 |
| **连接页** | ✅ TCP/UDP 端点 + 按端口查找 + 断开 | ❌ | M4 |
| **历史页** | ✅ 30 天 + 点曲线查当时最忙进程 | ❌ | M5 |
| **组件页** | ✅ 托盘/悬停卡片/桌面监控/任务栏监控 | ❌ | M6 |
| **设置页** | ✅ | ❌ | M7 |
| **关于页** | ✅ | ❌ | M7 |
| **跨页面** | | | |
| 全局热键 Ctrl+Alt+Esc | ✅ | ❌ | M6 |
| 右键菜单 + 规则 | ✅ | ❌ | M6 |
| 文件占用（拖入文件） | ✅ | ❌ | M8 |
| 拾取窗口定位进程 | ✅ | ❌ | M8 |
| 运行新任务（五种身份） | ✅ | ❌ | M8 |
| 重启资源管理器 | ✅ | ❌ | M8 |
| **权限体系** | ✅ 标准/特权服务/管理员三档 | ❌ | M10 |
| **替换系统任务管理器** | ✅ 响应 Ctrl+Shift+Esc | ❌ | M11 |
| **外观** | ✅ Mica / 强调色 / 深浅主题 | 部分（主题变量已用） | M7 |
| **国际化** | ✅ 14 种语言 | ❌ | M7 |
| **应用内更新** | ✅ 稳定/测试通道 + Minisign 校验 | ❌ | M12 |
| **AI 访问（MCP）** | ✅ 只读查询 | ❌ | M13 |
| **性能指标** | ✅ 页面切换 28–52ms、冷启动 739ms | 未测量 | 贯穿 |

## 里程碑计划

每个里程碑结束都应满足：`cargo test --workspace` 绿、`cargo clippy` 零警告、CI 绿、`--probe` 有真实输出。

### M0：基础设施（已完成）

- 三层骨架、CI、`--probe` 诊断模式。

### M1：进程页完整化

**目标**：进程页达到 Argus 同等可用度。

**新增 crate/模块**：
- `winmonitor-core/src/identity.rs` — `ProcessIdentity { pid, started_at_unix }`，所有进程操作前核验，防 PID 复用
- `winmonitor-core/src/actions.rs` — `#[cfg(windows)]` 进程操作：结束、优先级、CPU 亲和性、效率模式
- `winmonitor-core/src/inspect.rs` — 句柄/模块/线程枚举（`#[cfg(windows)]`）
- `winmonitor-view-logic/src/grouping.rs` — 按应用分组、进程树构建
- `winmonitor-view-logic/src/columns.rs` — 列定义与可见性
- `winmonitor-app/src/process_detail.rs` — 进程检查面板
- `winmonitor-app/src/overview_band.rs` — 概况带（5 张卡片 + 曲线）

**关键设计**：
- 进程树用 `parent_pid` 构建；孤儿进程（父已退出）挂到根
- 分组按可执行文件路径聚合，子进程归入父组
- 结束进程树 = 后序遍历收集 PID，逐个核验 `ProcessIdentity` 后结束
- 操作前必须核验 `pid + started_at_unix` 都匹配，否则放弃并报错

**估算**：2–3 周（假设有 Windows 机器）

**验收**：`--probe` 能打出生效的优先级修改；结束进程树对目标进程及其子进程全部生效；PID 复用场景下操作被拒绝。

### M2：性能页

**目标**：CPU / 内存 / 磁盘 / 网络 / GPU 的实时读数与曲线。

**新增**：
- `winmonitor-core/src/cpu.rs` — 每核心占用、频率（PDH）
- `winmonitor-core/src/memory.rs` — 内存明细（提交量、缓存、分页池、工作集）
- `winmonitor-core/src/disk.rs` — 磁盘活动率、队列长度、容量
- `winmonitor-core/src/network.rs` — 全局与按进程流量（ETW 或 PDH）
- `winmonitor-core/src/gpu.rs` — GPU 占用、显存、温度（NVML / ADL / IGCL）
- `winmonitor-view-logic/src/history_series.rs` — 定长环形缓冲 + 曲线分桶
- `winmonitor-app/src/performance_page.rs`

**关键设计**：
- 曲线用采样时间戳，不做插值造假
- 定长环形缓冲（`VecDeque` + 容量上限），不做无限增长
- GPU 采集按厂商分后端，缺失标"未知"而不是 0

**估算**：2–3 周

### M3：服务页 + 启动页

**新增**：
- `winmonitor-core/src/services.rs` — SCM 枚举、启停、改启动类型
- `winmonitor-core/src/startup.rs` — 注册表 Run 键、启动文件夹、计划任务
- `winmonitor-app/src/services_page.rs`、`startup_page.rs`

**注意**：改服务启动类型和删除启动项需要管理员权限 → 依赖 M10 的权限体系；M3 先做只读 + 提权后可用。

**估算**：2 周

### M4：连接页

**新增**：
- `winmonitor-core/src/endpoints.rs` — `GetExtendedTcpTable` / `GetExtendedUdpTable`
- `winmonitor-app/src/connections_page.rs`

**关键设计**：
- 端点表每拍全量刷新（几百到几千条），排序筛选放逻辑层
- 按端口搜索是双向的：监听该端口的 + 连接该端口的
- 断连用 `SetTcpEntry`（需要管理员）

**估算**：1–2 周

### M5：历史页

**目标**：默认保留 30 天历史，可点曲线查看当时最忙的进程。

**新增**：
- `winmonitor-core/src/history.rs` — 落盘格式、分桶、清理策略
- `winmonitor-view-logic/src/history_buckets.rs` — 时间范围聚合
- `winmonitor-app/src/history_page.rs`

**关键设计（照 Argus 架构文档的思路）**：
- 采样时除了快照，还要记录"当时 Top-N 进程"，否则回溯时无法回答"谁最忙"
- 落盘用按天分片 + `bincode`；30 天 × 1s 间隔要控制体积（分桶降采样：1s → 1min 聚合）
- 存储单一来源：只有一个写入路径，读取按时间范围懒加载

**估算**：3 周（含存储格式设计与迁移）

### M6：组件页 + 托盘 + 全局热键 + 右键菜单

**新增**：
- `winmonitor-app/src/tray.rs` — 托盘图标实时 CPU
- `winmonitor-app/src/hotkeys.rs` — 全局热键注册
- `winmonitor-app/src/context_menu.rs` — 右键菜单 + 规则
- `winmonitor-app/src/widgets.rs` — 桌面监控 / 任务栏监控

**估算**：2–3 周

### M7：设置页 + 关于页 + 外观 + 国际化

**新增**：
- `winmonitor-app/src/settings.rs` — 设置持久化（单一配置文件）
- `winmonitor-app/src/i18n.rs` — 14 种语言
- 主题：Mica 材质、跟随系统强调色

**关键设计**：
- 设置**单一来源**：一个配置文件，不在多处各存一份
- i18n 用编译期宏生成 key，避免运行时查表开销

**估算**：3–4 周（翻译工作量另算）

### M8：文件占用 + 拾取窗口 + 运行新任务 + 重启资源管理器

**新增**：
- `winmonitor-core/src/file_locks.rs` — 重启管理器 API / `NtQueryInformationFile`
- `winmonitor-app/src/picker.rs` — 窗口拾取

**关键设计**：文件占用查询可能很慢，放有界工作线程 + 超时回收（照 Argus 的做法）。

**估算**：2 周

### M9：硬件深度读数（内核驱动）⚠️

**阻塞项**。需要：驱动签名证书、PawnIO 模块适配、寄存器布局自行实现。

**建议**：先评估是否真的需要。如果只是自用，砍掉这一项。

**估算**：4–8 周 + 证书成本

### M10：权限体系（特权服务）⚠️

**阻塞项**。安全关键模块。

**新增**：`crates/winmonitor-service` — Windows 服务、管道通信、授权范围

**估算**：3–4 周

### M11：替换系统任务管理器

依赖 M10。写注册表 `Image File Execution Options\taskmgr.exe` + 辅助程序。

**估算**：1 周

### M12：应用内更新 + 代码签名 ⚠️

**阻塞项**。需要签名证书（或 SignPath，仅限开源）。

**估算**：2 周 + 证书成本

### M13：AI 访问（MCP）

只读 MCP 工具，暴露进程、性能、历史、服务、启动项查询。默认关闭。

**估算**：1–2 周

## 总估算

| 范围 | 里程碑 | 估算 |
|---|---|---|
| 可用产品 | M1–M5 | 约 10–13 周 |
| 功能面对齐（不含驱动/签名/更新） | M1–M8 + M10–M11 | 约 20–26 周 |
| 全量对齐 | M1–M13 | 约 28–38 周 |

以上假设**有 Windows 机器**且**单人全职**。没有 Windows 机器时 M1–M4 的实际耗时无法估计。

## 建议的推进顺序

1. **先解决 Windows 机器**（阻塞 1）。没有它，M1 之后全部无法验证。
2. **M1–M2**：做出真正可用的进程页 + 性能页。
3. **M3–M5**：服务、启动项、连接、历史。此时已是完整可替代任务管理器的产品。
4. **再评估** M9/M10/M12 三个阻塞项是否值得做——它们加起来占一半以上工期，且有证书成本。

## 待拍板

1. **Windows 机器怎么解决？** 买一台 / 云主机（Azure、AWS 按小时）/ 借一台 / 用 Windows 虚拟机。这是最高优先级，没有它计划无法推进。
2. **范围定到哪？** 全量对齐（M1–M13，28–38 周），还是先做到可用产品（M1–M5，10–13 周）？
3. **M9 硬件深度读数要不要做？** 需要驱动签名证书（EV，成本 ¥3000–8000/年）+ 4–8 周。
4. **许可证保持 Apache-2.0 吗？** 保持则彻底与 Argus 代码绝缘。开源的话可以申请 SignPath 免费签名。
5. **14 种语言是刚需吗？** 翻译工作量另算；如果自用，只做中英。
6. **发布目标是什么？** 自用 / 内部工具 / 公开发布 / 商业化？决定 M12（更新+签名）和 M11（替换任务管理器）做不做。
