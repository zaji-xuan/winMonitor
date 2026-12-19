//! 诊断模式：`winmonitor --probe [拍数]` 与 `winmonitor --probe-modes [拍数]`。
//!
//! 界面正常打开并渲染，但每渲染一次就把读到的快照摘要打到标准错误，
//! 打满指定拍数后退出。用于没有屏幕录制权限、或在 CI 里验证
//! "采样线程 → 通道 → 实体 → 渲染"整条链路确实通。
//!
//! `--probe-modes` 额外在每次渲染后轮转视图模式（列表 → 进程树 → 应用），
//! 用于验证三种视图在真实数据上的显示行数。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use winmonitor_core::Snapshot;
use winmonitor_view_logic::{format_bytes, format_rate};

use crate::process_table::ViewMode;

static ENABLED: AtomicBool = AtomicBool::new(false);
static CYCLE_MODES: AtomicBool = AtomicBool::new(false);
static RENDERS: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(0);
static MODE_INDEX: AtomicUsize = AtomicUsize::new(0);

/// 解析命令行。返回 true 表示进入诊断模式。
pub fn init_from_args() -> bool {
    let mut args = std::env::args().skip(1);

    let (cycle, limit_arg) = match args.next().as_deref() {
        Some("--probe") => (false, args.next()),
        Some("--probe-modes") => (true, args.next()),
        _ => return false,
    };

    let limit = limit_arg
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(5);

    ENABLED.store(true, Ordering::Relaxed);
    CYCLE_MODES.store(cycle, Ordering::Relaxed);
    LIMIT.store(limit, Ordering::Relaxed);

    eprintln!(
        "probe: 目标渲染次数 {limit}，模式轮转 {}",
        if cycle { "开" } else { "关" }
    );
    true
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// 是否需要轮转视图模式。
pub fn cycles_modes() -> bool {
    CYCLE_MODES.load(Ordering::Relaxed)
}

/// 取下一个视图模式。仅在 `cycles_modes()` 为真时有意义。
pub fn next_mode() -> ViewMode {
    let index = MODE_INDEX.fetch_add(1, Ordering::Relaxed);
    ViewMode::ALL[index % ViewMode::ALL.len()]
}

/// 报告一次渲染读到的数据；达到上限后退出进程。
///
/// `visible_count` 是当前视图模式下的显示行数：列表视图应等于筛选后的进程数，
/// 树视图可能因保留祖先而更多，应用视图应等于分组数。
pub fn report(snapshot: &Snapshot, mode: ViewMode, visible_count: usize) {
    let seen = RENDERS.fetch_add(1, Ordering::Relaxed) + 1;
    let limit = LIMIT.load(Ordering::Relaxed);

    eprintln!(
        "probe: render={seen} seq={} interval={:.3}s cpu={:.1}% mem={}/{} disk_r={} disk_w={} net_rx={} net_tx={} processes={} mode={} visible={}",
        snapshot.seq,
        snapshot.interval_secs,
        snapshot.totals.cpu_percent,
        format_bytes(snapshot.totals.memory_used_bytes),
        format_bytes(snapshot.totals.memory_total_bytes),
        format_rate(snapshot.totals.disk_read_bps),
        format_rate(snapshot.totals.disk_write_bps),
        format_rate(snapshot.totals.net_rx_bps),
        format_rate(snapshot.totals.net_tx_bps),
        snapshot.processes.len(),
        mode.label(),
        visible_count,
    );

    if limit > 0 && seen >= limit {
        eprintln!("probe: 达到 {limit} 次渲染，退出");
        std::process::exit(0);
    }
}
