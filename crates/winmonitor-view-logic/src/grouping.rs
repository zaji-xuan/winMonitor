//! 按应用分组：把同一可执行文件启动的进程聚成一行。
//!
//! 聚合键优先用可执行文件路径，拿不到时退回进程名。
//! 分组行显示组内汇总值，展开后显示各进程。

use std::collections::HashMap;

use winmonitor_core::ProcessRow;

use crate::sort::{compare_rows, matches_filter, SortColumn, SortDirection, ViewOptions};

/// 一个应用分组。
#[derive(Debug, Clone)]
pub struct AppGroup {
    /// 显示名：进程名（组内第一个成员的名字）。
    pub name: String,
    /// 聚合键：可执行文件路径或进程名。
    pub key: String,
    /// 组内进程在快照中的下标，已按 `options` 排序。
    pub members: Vec<usize>,
    /// 组内 CPU 占用之和。
    pub cpu_percent: f32,
    /// 组内内存之和，字节。
    pub memory_bytes: u64,
    /// 组内磁盘读速率之和，字节/秒。
    pub disk_read_bps: u64,
    /// 组内磁盘写速率之和，字节/秒。
    pub disk_write_bps: u64,
}

impl AppGroup {
    /// 组内进程数。
    pub fn process_count(&self) -> usize {
        self.members.len()
    }
}

/// 聚合键：优先可执行文件路径，退回进程名。
fn group_key(row: &ProcessRow) -> String {
    row.exe_path
        .clone()
        .unwrap_or_else(|| row.name.to_lowercase())
}

/// 按应用分组。组按 `options` 排序，组内成员也按 `options` 排序。
///
/// 筛选非空时只保留命中的进程；组内全部被筛掉则整组不出现。
pub fn group_by_app(rows: &[ProcessRow], options: &ViewOptions) -> Vec<AppGroup> {
    // 保持首次出现的顺序，避免 HashMap 迭代顺序让显示跳动。
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();

    for (index, row) in rows.iter().enumerate() {
        if !matches_filter(row, options) {
            continue;
        }
        let key = group_key(row);
        match groups.get_mut(&key) {
            Some(members) => members.push(index),
            None => {
                order.push(key.clone());
                groups.insert(key, vec![index]);
            }
        }
    }

    let mut result: Vec<AppGroup> = order
        .into_iter()
        .filter_map(|key| {
            let mut members = groups.remove(&key)?;
            members.sort_by(|&a, &b| compare_rows(&rows[a], &rows[b], options));

            let mut group = AppGroup {
                name: rows[members[0]].name.clone(),
                key,
                members,
                cpu_percent: 0.0,
                memory_bytes: 0,
                disk_read_bps: 0,
                disk_write_bps: 0,
            };

            for &index in &group.members {
                let row = &rows[index];
                group.cpu_percent += row.cpu_percent;
                group.memory_bytes = group.memory_bytes.saturating_add(row.memory_bytes);
                group.disk_read_bps = group.disk_read_bps.saturating_add(row.disk_read_bps);
                group.disk_write_bps = group.disk_write_bps.saturating_add(row.disk_write_bps);
            }

            Some(group)
        })
        .collect();

    result.sort_by(|a, b| compare_groups(a, b, options));
    result
}

/// 按 `options` 比较两个分组。
pub fn compare_groups(
    left: &AppGroup,
    right: &AppGroup,
    options: &ViewOptions,
) -> std::cmp::Ordering {
    let ordering = match options.sort_by {
        SortColumn::Name => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
        // 分组没有单一 PID，按进程数代替，避免排序时出现无意义的顺序。
        SortColumn::Pid => left.process_count().cmp(&right.process_count()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{row, with_exe};

    fn by_cpu_desc() -> ViewOptions {
        ViewOptions::default()
    }

    fn keys(groups: &[AppGroup]) -> Vec<String> {
        groups.iter().map(|g| g.key.clone()).collect()
    }

    #[test]
    fn groups_processes_sharing_exe_path() {
        let rows = vec![
            with_exe(1, "chrome", "/apps/chrome", 1.0, 10),
            with_exe(2, "chrome", "/apps/chrome", 2.0, 20),
            with_exe(3, "code", "/apps/code", 5.0, 30),
        ];
        let groups = group_by_app(&rows, &by_cpu_desc());

        assert_eq!(groups.len(), 2);
        let chrome = groups.iter().find(|g| g.key == "/apps/chrome").unwrap();
        assert_eq!(chrome.process_count(), 2);
        assert_eq!(chrome.cpu_percent, 3.0);
        assert_eq!(chrome.memory_bytes, 30);
    }

    #[test]
    fn falls_back_to_process_name_when_exe_missing() {
        let rows = vec![row(1, "daemon", 1.0, 10), row(2, "daemon", 2.0, 20)];
        let groups = group_by_app(&rows, &by_cpu_desc());

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].key, "daemon");
        assert_eq!(groups[0].process_count(), 2);
    }

    #[test]
    fn same_name_different_exe_stays_separate() {
        let rows = vec![
            with_exe(1, "app", "/a/app", 1.0, 10),
            with_exe(2, "app", "/b/app", 1.0, 10),
        ];
        let groups = group_by_app(&rows, &by_cpu_desc());
        assert_eq!(groups.len(), 2, "不同路径应分成两组");
    }

    #[test]
    fn name_fallback_is_case_insensitive() {
        let rows = vec![row(1, "Daemon", 1.0, 10), row(2, "daemon", 1.0, 10)];
        let groups = group_by_app(&rows, &by_cpu_desc());
        assert_eq!(groups.len(), 1, "同名不同大小写应归为一组");
    }

    #[test]
    fn groups_are_sorted_by_cpu_descending() {
        let rows = vec![
            with_exe(1, "low", "/low", 1.0, 10),
            with_exe(2, "high", "/high", 9.0, 10),
            with_exe(3, "mid", "/mid", 5.0, 10),
        ];
        let groups = group_by_app(&rows, &by_cpu_desc());
        assert_eq!(keys(&groups), vec!["/high", "/mid", "/low"]);
    }

    #[test]
    fn group_totals_saturate_instead_of_overflowing() {
        let rows = vec![
            with_exe(1, "a", "/a", 0.0, u64::MAX),
            with_exe(2, "a", "/a", 0.0, 1),
        ];
        let groups = group_by_app(&rows, &by_cpu_desc());
        assert_eq!(groups[0].memory_bytes, u64::MAX, "溢出时应饱和而非回绕");
    }

    #[test]
    fn filter_drops_non_matching_processes_and_empty_groups() {
        let rows = vec![
            with_exe(1, "chrome", "/chrome", 1.0, 10),
            with_exe(2, "chrome-helper", "/chrome", 1.0, 10),
            with_exe(3, "code", "/code", 1.0, 10),
        ];
        let options = ViewOptions {
            filter: "chrome".to_string(),
            ..by_cpu_desc()
        };
        let groups = group_by_app(&rows, &options);

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].key, "/chrome");
        assert_eq!(groups[0].process_count(), 2);
    }

    #[test]
    fn empty_input_yields_no_groups() {
        assert!(group_by_app(&[], &by_cpu_desc()).is_empty());
    }

    #[test]
    fn members_are_sorted_within_group() {
        let rows = vec![
            with_exe(1, "app", "/app", 1.0, 10),
            with_exe(2, "app", "/app", 9.0, 10),
            with_exe(3, "app", "/app", 5.0, 10),
        ];
        let groups = group_by_app(&rows, &by_cpu_desc());
        let cpus: Vec<f32> = groups[0]
            .members
            .iter()
            .map(|&i| rows[i].cpu_percent)
            .collect();
        assert_eq!(cpus, vec![9.0, 5.0, 1.0]);
    }

    #[test]
    fn group_name_comes_from_first_member() {
        let rows = vec![
            with_exe(1, "chrome", "/chrome", 1.0, 10),
            with_exe(2, "chrome-helper", "/chrome", 1.0, 10),
        ];
        let groups = group_by_app(&rows, &by_cpu_desc());
        assert_eq!(groups[0].name, "chrome");
    }
}
