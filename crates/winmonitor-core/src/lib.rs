//! winMonitor 采集层：领域模型 + 系统采集。
//!
//! 领域模型（`snapshot`）无条件编译；平台采集（`collector`）通过 `sysinfo`
//! 在 Windows / macOS / Linux 上都能跑，因此开发机不需要 Windows 也能验证。

pub mod collector;
pub mod snapshot;

pub use collector::{Collector, CollectorError};
pub use snapshot::{ProcessRow, Snapshot, SystemTotals};
