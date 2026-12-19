//! 纯界面逻辑：排序、筛选、单位换算。
//!
//! 这个 crate 不依赖 GPUI，也不依赖任何平台接口，
//! 所以在没有 Windows 机器的情况下也能完整测试。

use winmonitor_core::ProcessRow;

/// 可排序的列。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Pid,
    Cpu,
    Memory,
    DiskRead,
    DiskWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// 排序与筛选条件。
#[derive(Debug, Clone)]
pub struct ViewOptions {
    pub sort_by: SortColumn,
    pub direction: SortDirection,
    /// 按进程名不区分大小写匹配的子串；空串表示不过滤。
    pub filter: String,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            sort_by: SortColumn::Cpu,
            direction: SortDirection::Descending,
            filter: String::new(),
        }
    }
}

/// 按当前条件产出可见行的下标，已按 `options` 排序。
///
/// 只返回下标，不克隆行数据：界面层用它索引不可变快照。
pub fn visible_indices(rows: &[ProcessRow], options: &ViewOptions) -> Vec<usize> {
    let needle = options.filter.trim().to_lowercase();
    let mut visible: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| needle.is_empty() || row.name.to_lowercase().contains(&needle))
        .map(|(index, _)| index)
        .collect();

    visible.sort_by(|&a, &b| {
        let (left, right) = (&rows[a], &rows[b]);
        let ordering = match options.sort_by {
            SortColumn::Name => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
            SortColumn::Pid => left.pid.cmp(&right.pid),
            SortColumn::Cpu => left.cpu_percent.total_cmp(&right.cpu_percent),
            SortColumn::Memory => left.memory_bytes.cmp(&right.memory_bytes),
            SortColumn::DiskRead => left.disk_read_bps.cmp(&right.disk_read_bps),
            SortColumn::DiskWrite => left.disk_write_bps.cmp(&right.disk_write_bps),
        };
        match options.direction {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        }
    });

    visible
}

/// 按当前条件产出可见行。返回引用，便于调用方直接读取字段。
pub fn visible_rows<'a>(rows: &'a [ProcessRow], options: &ViewOptions) -> Vec<&'a ProcessRow> {
    visible_indices(rows, options)
        .into_iter()
        .map(|index| &rows[index])
        .collect()
}

/// 把字节数格式化成人类可读的单位。
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// 把字节/秒格式化成人类可读的速率。
pub fn format_rate(bytes_per_sec: u64) -> String {
    format!("{}/s", format_bytes(bytes_per_sec))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessRow {
        ProcessRow {
            pid,
            parent_pid: None,
            name: name.to_string(),
            cpu_percent: cpu,
            memory_bytes: memory,
            disk_read_bps: 0,
            disk_write_bps: 0,
            cpu_time_secs: 0.0,
            thread_count: 1,
            started_at_unix: 0,
        }
    }

    #[test]
    fn formats_bytes_with_units() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024 * 3), "3.0 MB");
    }

    #[test]
    fn formats_rate_with_suffix() {
        assert_eq!(format_rate(1024), "1.0 KB/s");
        assert_eq!(format_rate(0), "0 B/s");
    }

    #[test]
    fn sorts_by_cpu_descending_by_default() {
        let rows = vec![
            row(1, "a", 1.0, 10),
            row(2, "b", 9.0, 20),
            row(3, "c", 5.0, 30),
        ];
        let visible = visible_rows(&rows, &ViewOptions::default());
        let pids: Vec<u32> = visible.iter().map(|r| r.pid).collect();
        assert_eq!(pids, vec![2, 3, 1]);
    }

    #[test]
    fn sorts_by_name_ascending_case_insensitively() {
        let rows = vec![row(1, "Zeta", 0.0, 0), row(2, "alpha", 0.0, 0)];
        let options = ViewOptions {
            sort_by: SortColumn::Name,
            direction: SortDirection::Ascending,
            filter: String::new(),
        };
        let visible = visible_rows(&rows, &options);
        let pids: Vec<u32> = visible.iter().map(|r| r.pid).collect();
        assert_eq!(pids, vec![2, 1]);
    }

    #[test]
    fn filters_by_name_substring_case_insensitively() {
        let rows = vec![
            row(1, "Code.exe", 0.0, 0),
            row(2, "chrome.exe", 0.0, 0),
            row(3, "CODE-helper", 0.0, 0),
        ];
        let options = ViewOptions {
            filter: "code".to_string(),
            ..ViewOptions::default()
        };
        let visible = visible_rows(&rows, &options);
        let pids: Vec<u32> = visible.iter().map(|r| r.pid).collect();
        assert_eq!(pids, vec![1, 3]);
    }

    #[test]
    fn empty_filter_keeps_every_row() {
        let rows = vec![row(1, "a", 0.0, 0), row(2, "b", 0.0, 0)];
        let options = ViewOptions {
            filter: "   ".to_string(),
            ..ViewOptions::default()
        };
        assert_eq!(visible_rows(&rows, &options).len(), 2);
    }
}
