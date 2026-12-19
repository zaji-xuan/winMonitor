//! 采集器：持有平台句柄，每调用一次 `sample()` 产出一拍不可变快照。
//!
//! 采集器只在采样线程里用，不跨线程共享；跨线程传的是产出的 `Arc<Snapshot>`。

use std::time::Instant;

use sysinfo::{Networks, System};

use crate::snapshot::{ProcessRow, Snapshot, SystemTotals};

/// 采集器初始化失败的原因。
#[derive(Debug)]
pub enum CollectorError {
    /// 平台句柄创建失败。
    Init(String),
}

impl std::fmt::Display for CollectorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Init(reason) => write!(f, "采集器初始化失败: {reason}"),
        }
    }
}

impl std::error::Error for CollectorError {}

pub struct Collector {
    system: System,
    networks: Networks,
    /// 上一拍的采样时刻，用来把"自上次刷新以来的字节数"换算成速率。
    last_sample: Option<Instant>,
    seq: u64,
}

impl Collector {
    pub fn new() -> Result<Self, CollectorError> {
        let system = System::new_all().map_err(|e| CollectorError::Init(e.to_string()))?;
        let networks =
            Networks::new_with_refreshed_list().map_err(|e| CollectorError::Init(e.to_string()))?;
        Ok(Self {
            system,
            networks,
            last_sample: None,
            seq: 0,
        })
    }

    /// 采一拍。首次调用的速率字段为 0，因为没有上一拍可做差分。
    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let interval_secs = self
            .last_sample
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);

        self.system.refresh_all();
        self.networks.refresh(true);

        let mut totals = SystemTotals {
            cpu_percent: self.system.global_cpu_usage(),
            memory_used_bytes: self.system.used_memory(),
            memory_total_bytes: self.system.total_memory(),
            ..SystemTotals::default()
        };

        let processes: Vec<ProcessRow> = self
            .system
            .processes()
            .values()
            .map(|p| {
                let disk = p.disk_usage();
                ProcessRow {
                    pid: p.pid().as_u32(),
                    parent_pid: p.parent().map(|pid| pid.as_u32()),
                    name: p.name().to_string_lossy().into_owned(),
                    exe_path: p.exe().map(|path| path.to_string_lossy().into_owned()),
                    cpu_percent: p.cpu_usage(),
                    memory_bytes: p.memory(),
                    disk_read_bps: per_second(disk.read_bytes, interval_secs),
                    disk_write_bps: per_second(disk.written_bytes, interval_secs),
                    cpu_time_secs: p.accumulated_cpu_time() as f64 / 1000.0,
                    thread_count: p.tasks().map_or(0, |t| t.len() as u32),
                    started_at_unix: p.start_time(),
                }
            })
            .collect();

        for (_, net) in &self.networks {
            totals.net_rx_bps = totals
                .net_rx_bps
                .saturating_add(per_second(net.received(), interval_secs));
            totals.net_tx_bps = totals
                .net_tx_bps
                .saturating_add(per_second(net.transmitted(), interval_secs));
        }

        for row in &processes {
            totals.disk_read_bps = totals.disk_read_bps.saturating_add(row.disk_read_bps);
            totals.disk_write_bps = totals.disk_write_bps.saturating_add(row.disk_write_bps);
        }

        self.seq += 1;
        self.last_sample = Some(now);

        Snapshot {
            interval_secs,
            seq: self.seq,
            totals,
            processes,
        }
    }
}

/// 把"本拍增量字节数"换算成字节/秒。首拍或间隔过短时返回 0，避免除出离谱的尖峰。
fn per_second(bytes: u64, interval_secs: f64) -> u64 {
    if interval_secs < 1e-3 {
        return 0;
    }
    (bytes as f64 / interval_secs) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_second_is_zero_without_interval() {
        assert_eq!(per_second(1_000_000, 0.0), 0);
        assert_eq!(per_second(1_000_000, 0.0001), 0);
    }

    #[test]
    fn per_second_normalizes_by_interval() {
        assert_eq!(per_second(2_000, 2.0), 1_000);
        assert_eq!(per_second(500, 0.5), 1_000);
    }

    #[test]
    fn collector_produces_increasing_seq_and_non_empty_processes() {
        let mut collector = Collector::new().expect("采集器应能初始化");
        let first = collector.sample();
        let second = collector.sample();

        assert_eq!(first.seq, 1);
        assert_eq!(second.seq, 2);
        assert!(!first.processes.is_empty(), "本机应至少有一个进程");
        assert!(second.interval_secs > 0.0, "第二拍应有正的时间跨度");
        assert!(second.totals.memory_total_bytes > 0);
    }
}
