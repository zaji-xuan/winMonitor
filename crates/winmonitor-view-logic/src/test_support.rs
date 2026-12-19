//! 测试夹具：构造 `ProcessRow` 的辅助函数。
//!
//! 只在测试编译时存在，不进发布二进制。

use winmonitor_core::ProcessRow;

/// 构造一行，`parent_pid` 与 `exe_path` 默认为空。
pub fn row(pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessRow {
    ProcessRow {
        pid,
        parent_pid: None,
        name: name.to_string(),
        exe_path: None,
        cpu_percent: cpu,
        memory_bytes: memory,
        disk_read_bps: 0,
        disk_write_bps: 0,
        cpu_time_secs: 0.0,
        thread_count: 1,
        started_at_unix: 0,
    }
}

/// 构造一行并指定父进程。
pub fn child(pid: u32, parent_pid: u32, name: &str, cpu: f32, memory: u64) -> ProcessRow {
    ProcessRow {
        parent_pid: Some(parent_pid),
        ..row(pid, name, cpu, memory)
    }
}

/// 构造一行并指定可执行文件路径。
pub fn with_exe(pid: u32, name: &str, exe: &str, cpu: f32, memory: u64) -> ProcessRow {
    ProcessRow {
        exe_path: Some(exe.to_string()),
        ..row(pid, name, cpu, memory)
    }
}
