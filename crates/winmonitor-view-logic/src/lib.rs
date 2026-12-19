//! 纯界面逻辑：排序、筛选、进程树、按应用分组、单位换算。
//!
//! 这个 crate 不依赖 GPUI，也不依赖任何平台接口，
//! 所以在没有 Windows 机器的情况下也能完整测试。

mod grouping;
mod sort;
mod tree;

#[cfg(test)]
pub(crate) mod test_support;

pub use grouping::{group_by_app, AppGroup};
pub use sort::{
    compare_rows, matches_filter, visible_indices, visible_rows, SortColumn, SortDirection,
    ViewOptions,
};
pub use tree::{subtree_indices, tree_entries, TreeEntry};

/// 把字节数格式化成人类可读的单位。
///
/// 单位表覆盖到 EB，保证 `u64::MAX` 也不会退化成天文数字的 TB。
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 7] = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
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

    #[test]
    fn formats_bytes_with_units() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024 * 3), "3.0 MB");
    }

    #[test]
    fn formats_bytes_at_unit_boundary() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(u64::MAX), "16.0 EB");
    }

    #[test]
    fn formats_rate_with_suffix() {
        assert_eq!(format_rate(1024), "1.0 KB/s");
        assert_eq!(format_rate(0), "0 B/s");
    }
}
