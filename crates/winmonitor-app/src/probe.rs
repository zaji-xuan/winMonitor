//! 诊断模式：`winmonitor --probe [拍数]`。
//!
//! 界面正常打开并渲染，但每渲染一次就把读到的快照摘要打到标准错误，
//! 打满指定拍数后退出。用于没有屏幕录制权限、或在 CI 里验证
//! "采样线程 → 通道 → 实体 → 渲染"整条链路确实通。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use winmonitor_core::Snapshot;
use winmonitor_view_logic::{format_bytes, format_rate};

static ENABLED: AtomicBool = AtomicBool::new(false);
static RENDERS: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(0);

/// 解析命令行。返回 true 表示进入诊断模式。
pub fn init_from_args() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--probe") {
        return false;
    }

    let limit = args
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(5);

    ENABLED.store(true, Ordering::Relaxed);
    LIMIT.store(limit, Ordering::Relaxed);
    eprintln!("probe: 目标渲染次数 {limit}");
    true
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// 报告一次渲染读到的数据；达到上限后退出进程。
pub fn report(snapshot: &Snapshot) {
    let seen = RENDERS.fetch_add(1, Ordering::Relaxed) + 1;
    let limit = LIMIT.load(Ordering::Relaxed);

    eprintln!(
        "probe: render={seen} seq={} interval={:.3}s cpu={:.1}% mem={}/{} disk_r={} disk_w={} net_rx={} net_tx={} processes={}",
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
    );

    if limit > 0 && seen >= limit {
        eprintln!("probe: 达到 {limit} 次渲染，退出");
        std::process::exit(0);
    }
}
