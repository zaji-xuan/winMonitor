//! 不可变快照：采样线程每拍产出一个 `Arc<Snapshot>`，界面层直接读，不做序列化。

use std::sync::Arc;

/// 单个进程的一行数据。字段都是"这一拍"的瞬时值，或与上一拍的差分。
#[derive(Debug, Clone)]
pub struct ProcessRow {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    /// 可执行文件完整路径；平台或权限拿不到时为 `None`。
    /// 按应用分组用它做聚合键，比按进程名更准。
    pub exe_path: Option<String>,
    /// CPU 占用百分比。sysinfo 的口径是"占单核的百分比"，多核时可能超过 100。
    pub cpu_percent: f32,
    /// 常驻内存，字节。
    pub memory_bytes: u64,
    /// 本拍磁盘读速率，字节/秒。
    pub disk_read_bps: u64,
    /// 本拍磁盘写速率，字节/秒。
    pub disk_write_bps: u64,
    /// 累计 CPU 时间，秒。
    pub cpu_time_secs: f64,
    /// 线程数；平台不提供时为 0。
    pub thread_count: u32,
    /// 进程启动时刻（Unix 秒）。与 pid 一起用于核验身份，防止 PID 复用后误操作。
    pub started_at_unix: u64,
}

/// 整机汇总读数。
#[derive(Debug, Clone, Default)]
pub struct SystemTotals {
    /// 全局 CPU 占用百分比（0.0–100.0）。
    pub cpu_percent: f32,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
}

/// 一拍的完整快照。产出后不可变，只以 `Arc` 共享。
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// 本拍覆盖的时间跨度，秒。速率字段都由它归一化。
    pub interval_secs: f64,
    /// 单调递增的拍号，界面据此判断是否漏拍。
    pub seq: u64,
    pub totals: SystemTotals,
    pub processes: Vec<ProcessRow>,
}

impl Snapshot {
    pub fn empty() -> Arc<Self> {
        Arc::new(Self::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_snapshot_is_zeroed() {
        let snap = Snapshot::empty();
        assert_eq!(snap.seq, 0);
        assert!(snap.processes.is_empty());
        assert_eq!(snap.totals.memory_total_bytes, 0);
    }
}
