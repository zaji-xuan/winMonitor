# winMonitor

Windows 资源监控桌面应用。Rust + [GPUI Kit](https://gpui-kit.com/) 原生渲染。

## 状态

早期骨架。已跑通：采样线程 → 快照通道 → GPUI 实体 → 进程表渲染。

## 架构

```
crates/winmonitor-core/         采集层：不可变快照 + 系统采集
crates/winmonitor-view-logic/   纯界面逻辑：排序、筛选、单位换算（不依赖 GPUI 与 OS）
crates/winmonitor-app/          GPUI 视图 + 采样调度
```

数据流：

```
采样线程(Collector) ──Arc<Snapshot>──> mpsc 通道 ──> 前台任务 ──> Entity<SnapshotStore>
                                                                        │
                                                        表格 delegate 按下标索引快照
```

- 采集在独立线程，不占 UI 线程。
- 快照产出后不可变，只以 `Arc` 共享；界面不逐拍序列化、不逐行克隆。
- 界面跟不上时只保留最新一拍，丢弃中间拍，不堆积。
- 可见行只存下标，表格只为可见范围渲染单元格。

## 开发

需要 Rust 1.100+、Node.js（GPUI Kit 构建链）、CMake。

```bash
cargo test --workspace        # 采集层与逻辑层测试，macOS 上可完整运行
cargo run -p winmonitor-app   # 启动应用
```

没有 Windows 机器时，平台专属采集靠 CI 的 `windows-latest` 验证。

### 诊断模式

没有屏幕录制权限、或在 CI 里验证整条链路时使用：

```bash
cargo run -p winmonitor-app -- --probe 5
```

窗口正常打开并渲染，每渲染一次把读到的快照摘要打到标准错误，打满指定次数后退出。

## 许可证

Apache-2.0。

## 致谢

架构分层与数据流设计参考了 [Argus](https://github.com/Ray-lea/Argus) 的公开架构文档。
未使用其代码：Argus 采用 AGPL-3.0-or-later，与本项目的 Apache-2.0 不兼容。
