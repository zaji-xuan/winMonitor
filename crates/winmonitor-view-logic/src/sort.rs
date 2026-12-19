//! 排序与筛选。

use std::cmp::Ordering;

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

/// 按当前条件比较两行。供平铺、树、分组三种视图共用，保证排序一致。
pub fn compare_rows(left: &ProcessRow, right: &ProcessRow, options: &ViewOptions) -> Ordering {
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
}

/// 判断一行是否匹配当前筛选条件。
pub fn matches_filter(row: &ProcessRow, options: &ViewOptions) -> bool {
    let needle = options.filter.trim().to_lowercase();
    needle.is_empty() || row.name.to_lowercase().contains(&needle)
}

/// 按当前条件产出可见行的下标，已按 `options` 排序。
///
/// 只返回下标，不克隆行数据：界面层用它索引不可变快照。
pub fn visible_indices(rows: &[ProcessRow], options: &ViewOptions) -> Vec<usize> {
    let mut visible: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| matches_filter(row, options))
        .map(|(index, _)| index)
        .collect();

    visible.sort_by(|&a, &b| compare_rows(&rows[a], &rows[b], options));
    visible
}

/// 按当前条件产出可见行。返回引用，便于调用方直接读取字段。
pub fn visible_rows<'a>(rows: &'a [ProcessRow], options: &ViewOptions) -> Vec<&'a ProcessRow> {
    visible_indices(rows, options)
        .into_iter()
        .map(|index| &rows[index])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::row;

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
    fn sorts_by_pid_ascending() {
        let rows = vec![row(30, "a", 0.0, 0), row(10, "b", 0.0, 0)];
        let options = ViewOptions {
            sort_by: SortColumn::Pid,
            direction: SortDirection::Ascending,
            filter: String::new(),
        };
        let visible = visible_rows(&rows, &options);
        let pids: Vec<u32> = visible.iter().map(|r| r.pid).collect();
        assert_eq!(pids, vec![10, 30]);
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

    #[test]
    fn compare_is_stable_for_equal_values() {
        let a = row(1, "same", 5.0, 100);
        let b = row(2, "same", 5.0, 100);
        let options = ViewOptions {
            sort_by: SortColumn::Cpu,
            direction: SortDirection::Descending,
            filter: String::new(),
        };
        assert_eq!(compare_rows(&a, &b, &options), Ordering::Equal);
    }
}
