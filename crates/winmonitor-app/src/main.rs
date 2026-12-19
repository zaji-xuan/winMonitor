//! winMonitor 界面层：GPUI 视图 + 采样调度。
//!
//! 数据流：独立采样线程持有 `Collector`，按间隔采集并把 `Arc<Snapshot>`
//! 送进通道 → 前台任务取走快照写入 `Entity<SnapshotStore>` → 表格 delegate
//! 每拍重建显示行。采集不占用 UI 线程，界面只读不可变快照。

mod probe;
mod process_table;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::Selectable;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::table::{DataTable, TableState};
use gpui_kit::component::ActiveTheme;
use gpui_kit::*;

use winmonitor_core::{Collector, Snapshot};
use winmonitor_view_logic::{format_bytes, format_rate};

use process_table::{ProcessTable, ViewMode};

/// 采样间隔。界面按同一节奏重绘。
const SAMPLE_INTERVAL: Duration = Duration::from_millis(1000);

/// 曲线保留的拍数。
const HISTORY_LEN: usize = 60;

/// 应用级共享状态：当前快照与历史曲线。
struct SnapshotStore {
    snapshot: Arc<Snapshot>,
    cpu_history: Vec<f32>,
}

impl SnapshotStore {
    fn new() -> Self {
        Self {
            snapshot: Snapshot::empty(),
            cpu_history: Vec::with_capacity(HISTORY_LEN),
        }
    }

    fn apply(&mut self, snapshot: Arc<Snapshot>) {
        self.cpu_history.push(snapshot.totals.cpu_percent);
        if self.cpu_history.len() > HISTORY_LEN {
            self.cpu_history.remove(0);
        }
        self.snapshot = snapshot;
    }
}

/// 启动采样线程，返回接收端。线程随发送端全部丢弃而结束。
fn spawn_sampler_thread() -> Receiver<Arc<Snapshot>> {
    let (tx, rx): (Sender<Arc<Snapshot>>, Receiver<Arc<Snapshot>>) = mpsc::channel();

    std::thread::Builder::new()
        .name("winmonitor-sampler".into())
        .spawn(move || {
            let mut collector = match Collector::new() {
                Ok(collector) => collector,
                Err(error) => {
                    eprintln!("winmonitor: {error}");
                    return;
                }
            };

            loop {
                let snapshot = Arc::new(collector.sample());
                // 界面关闭后接收端被丢弃，发送失败即退出线程。
                if tx.send(snapshot).is_err() {
                    break;
                }
                std::thread::sleep(SAMPLE_INTERVAL);
            }
        })
        .expect("采样线程应能启动");

    rx
}

struct MonitorView {
    store: Entity<SnapshotStore>,
    table: Entity<TableState<ProcessTable>>,
    /// 搜索框状态。
    search: Entity<InputState>,
    /// 上一次同步进 delegate 的搜索词，避免每拍重复重建。
    applied_filter: String,
    /// 持有采样任务句柄；丢弃即取消。
    _sampler: Task<()>,
}

impl MonitorView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.new(|_| SnapshotStore::new());
        let table = cx.new(|cx| TableState::new(ProcessTable::new(), window, cx).sortable(true));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索进程名"));

        let rx = spawn_sampler_thread();

        let sampler = cx.spawn({
            let store = store.clone();
            let table = table.clone();
            async move |_this, cx| {
                loop {
                    // 定时器不阻塞 UI 线程；期间界面照常响应输入与重绘。
                    cx.background_executor().timer(SAMPLE_INTERVAL).await;

                    // 只保留最新一拍：界面跟不上时丢弃中间拍，不堆积。
                    let mut latest = None;
                    while let Ok(snapshot) = rx.try_recv() {
                        latest = Some(snapshot);
                    }
                    let Some(snapshot) = latest else { continue };

                    // 任务句柄由 MonitorView 持有，视图销毁即取消循环，
                    // 所以这里不需要再判断实体是否还在。
                    let snapshot = store.update(cx, |store, cx| {
                        store.apply(snapshot);
                        cx.notify();
                        store.snapshot.clone()
                    });

                    table.update(cx, |state, cx| {
                        state.delegate_mut().set_snapshot(snapshot);
                        state.refresh(cx);
                        cx.notify();
                    });
                }
            }
        });

        Self {
            store,
            table,
            search,
            applied_filter: String::new(),
            _sampler: sampler,
        }
    }

    /// 把搜索框的当前值同步进表格 delegate。值没变时不重建。
    fn sync_filter(&mut self, cx: &mut Context<Self>) {
        let current = self.search.read(cx).value().to_string();
        if current == self.applied_filter {
            return;
        }
        self.applied_filter = current.clone();

        let table = self.table.clone();
        table.update(cx, |state, cx| {
            state.delegate_mut().set_filter(current);
            state.refresh(cx);
            cx.notify();
        });
    }

    /// 切换视图模式。
    fn set_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        let table = self.table.clone();
        table.update(cx, |state, cx| {
            state.delegate_mut().set_mode(mode);
            state.refresh(cx);
            cx.notify();
        });
    }

    /// 当前视图模式。
    fn current_mode(&self, cx: &App) -> ViewMode {
        self.table.read(cx).delegate().mode()
    }

    /// 当前显示行数。
    fn visible_count(&self, cx: &App) -> usize {
        self.table.read(cx).delegate().visible_count()
    }
}

impl Render for MonitorView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 诊断模式下的模式轮转：每次渲染换一个视图，验证三种视图都能重建。
        if probe::cycles_modes() {
            let next = probe::next_mode();
            self.set_mode(next, cx);
        }

        // 搜索框内容可能已被用户改动，先同步进 delegate。
        self.sync_filter(cx);

        let mode = self.current_mode(cx);
        let visible_count = self.visible_count(cx);

        let store = self.store.read(cx);
        let totals = &store.snapshot.totals;
        let process_count = store.snapshot.processes.len();

        // 诊断模式：把渲染实际读到的数据打到标准错误，用于无人值守验证。
        if probe::enabled() {
            probe::report(&store.snapshot, mode, visible_count);
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            .gap_2()
            .p_3()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(format!("CPU {:.1}%", totals.cpu_percent))
                    .child(format!(
                        "内存 {} / {}",
                        format_bytes(totals.memory_used_bytes),
                        format_bytes(totals.memory_total_bytes)
                    ))
                    .child(format!("磁盘读 {}", format_rate(totals.disk_read_bps)))
                    .child(format!("磁盘写 {}", format_rate(totals.disk_write_bps)))
                    .child(format!("网络 ↓{}", format_rate(totals.net_rx_bps)))
                    .child(format!("网络 ↑{}", format_rate(totals.net_tx_bps)))
                    .child(format!("进程 {process_count}，显示 {visible_count}")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(260.))
                            .child(Input::new(&self.search).cleanable(true)),
                    )
                    .children(ViewMode::ALL.map(|candidate| {
                        Button::new(ElementId::Name(format!("mode-{:?}", candidate).into()))
                            .label(candidate.label())
                            .outline()
                            .selected(candidate == mode)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.set_mode(candidate, cx);
                                // 切换视图后焦点回到搜索框，方便继续输入。
                                view.search.update(cx, |state, cx| {
                                    state.focus(window, cx);
                                });
                            }))
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(DataTable::new(&self.table).bordered(true).stripe(true)),
            )
    }
}

fn main() {
    probe::init_from_args();

    application().with_assets(assets::Assets).run(|cx| {
        init(cx);

        open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| MonitorView::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
