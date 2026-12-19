//! 进程表的 delegate：持有当前快照与显示行。
//!
//! 三种视图（列表 / 树 / 按应用）共用同一套列和排序条件，
//! 只是"第 N 行显示什么"不同。显示行只存下标，不克隆进程行；
//! 表格只为可见范围调用 `render_td`。

use std::sync::Arc;

use gpui_kit::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui_kit::*;

use winmonitor_core::Snapshot;
use winmonitor_view_logic::{
    format_bytes, format_rate, group_by_app, tree_entries, visible_indices, SortColumn,
    SortDirection, ViewOptions,
};

/// 进程页的三种视图。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// 平铺列表。
    List,
    /// 按父子关系缩进。
    Tree,
    /// 按可执行文件聚合成组。
    Apps,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::List, ViewMode::Tree, ViewMode::Apps];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::List => "列表",
            ViewMode::Tree => "进程树",
            ViewMode::Apps => "应用",
        }
    }
}

/// 表格里的一行：要么是单个进程，要么是应用分组。
#[derive(Debug, Clone, Copy)]
enum DisplayRow {
    /// 单个进程：`snapshot.processes` 的下标 + 缩进深度。
    Process { index: usize, depth: u32 },
    /// 应用分组：`groups` 的下标。
    Group { group_ix: usize },
}

pub struct ProcessTable {
    snapshot: Arc<Snapshot>,
    options: ViewOptions,
    mode: ViewMode,
    /// 当前显示行。
    display: Vec<DisplayRow>,
    /// 应用视图的分组数据；非应用视图时为空。
    groups: Vec<winmonitor_view_logic::AppGroup>,
    columns: Vec<Column>,
}

impl ProcessTable {
    pub fn new() -> Self {
        Self {
            snapshot: Snapshot::empty(),
            options: ViewOptions::default(),
            mode: ViewMode::List,
            display: Vec::new(),
            groups: Vec::new(),
            columns: vec![
                Column::new("name", "名称").width(260.).sortable(),
                Column::new("pid", "PID").width(80.).sortable().text_right(),
                Column::new("cpu", "CPU %")
                    .width(90.)
                    .sortable()
                    .text_right(),
                Column::new("memory", "内存")
                    .width(110.)
                    .sortable()
                    .text_right(),
                Column::new("disk_read", "磁盘读")
                    .width(110.)
                    .sortable()
                    .text_right(),
                Column::new("disk_write", "磁盘写")
                    .width(110.)
                    .sortable()
                    .text_right(),
            ],
        }
    }

    /// 换上新快照并重建显示行。
    pub fn set_snapshot(&mut self, snapshot: Arc<Snapshot>) {
        self.snapshot = snapshot;
        self.rebuild_display();
    }

    /// 切换视图。
    pub fn set_mode(&mut self, mode: ViewMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.rebuild_display();
    }

    pub fn mode(&self) -> ViewMode {
        self.mode
    }

    /// 设置搜索词。
    pub fn set_filter(&mut self, filter: String) {
        if self.options.filter == filter {
            return;
        }
        self.options.filter = filter;
        self.rebuild_display();
    }

    /// 当前显示行数。
    pub fn visible_count(&self) -> usize {
        self.display.len()
    }

    fn rebuild_display(&mut self) {
        let rows = &self.snapshot.processes;

        match self.mode {
            ViewMode::List => {
                self.groups.clear();
                self.display = visible_indices(rows, &self.options)
                    .into_iter()
                    .map(|index| DisplayRow::Process { index, depth: 0 })
                    .collect();
            }
            ViewMode::Tree => {
                self.groups.clear();
                self.display = tree_entries(rows, &self.options)
                    .into_iter()
                    .map(|entry| DisplayRow::Process {
                        index: entry.index,
                        depth: entry.depth,
                    })
                    .collect();
            }
            ViewMode::Apps => {
                self.groups = group_by_app(rows, &self.options);
                self.display = (0..self.groups.len())
                    .map(|group_ix| DisplayRow::Group { group_ix })
                    .collect();
            }
        }
    }

    fn cell_text(&self, row_ix: usize, col_ix: usize) -> String {
        let Some(display) = self.display.get(row_ix) else {
            return String::new();
        };
        let Some(column) = self.columns.get(col_ix) else {
            return String::new();
        };

        match display {
            DisplayRow::Process { index, depth } => {
                let Some(row) = self.snapshot.processes.get(*index) else {
                    return String::new();
                };
                match column.key.as_ref() {
                    "name" => {
                        // 树视图按深度缩进，每层两个空格。
                        let indent = "  ".repeat(*depth as usize);
                        format!("{indent}{}", row.name)
                    }
                    "pid" => row.pid.to_string(),
                    "cpu" => format!("{:.1}", row.cpu_percent),
                    "memory" => format_bytes(row.memory_bytes),
                    "disk_read" => format_rate(row.disk_read_bps),
                    "disk_write" => format_rate(row.disk_write_bps),
                    _ => String::new(),
                }
            }
            DisplayRow::Group { group_ix } => {
                let Some(group) = self.groups.get(*group_ix) else {
                    return String::new();
                };
                match column.key.as_ref() {
                    "name" => format!("{} ({})", group.name, group.process_count()),
                    // 分组没有单一 PID，留空比编造一个值诚实。
                    "pid" => String::new(),
                    "cpu" => format!("{:.1}", group.cpu_percent),
                    "memory" => format_bytes(group.memory_bytes),
                    "disk_read" => format_rate(group.disk_read_bps),
                    "disk_write" => format_rate(group.disk_write_bps),
                    _ => String::new(),
                }
            }
        }
    }
}

impl TableDelegate for ProcessTable {
    fn columns_count(&self, _cx: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.display.len()
    }

    fn column(&self, col_ix: usize, _cx: &App) -> Column {
        self.columns[col_ix].clone()
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div().child(self.cell_text(row_ix, col_ix))
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _cx: &App) -> Option<SharedString> {
        Some(self.cell_text(row_ix, col_ix).into())
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) {
        let Some(column) = self.columns.get(col_ix) else {
            return;
        };

        let sort_by = match column.key.as_ref() {
            "name" => SortColumn::Name,
            "pid" => SortColumn::Pid,
            "cpu" => SortColumn::Cpu,
            "memory" => SortColumn::Memory,
            "disk_read" => SortColumn::DiskRead,
            "disk_write" => SortColumn::DiskWrite,
            _ => return,
        };

        let direction = match sort {
            ColumnSort::Ascending => SortDirection::Ascending,
            ColumnSort::Descending => SortDirection::Descending,
            // 未排序时回到默认：CPU 降序。保留当前搜索词。
            ColumnSort::Default => {
                self.options.sort_by = ViewOptions::default().sort_by;
                self.options.direction = ViewOptions::default().direction;
                self.rebuild_display();
                return;
            }
        };

        self.options.sort_by = sort_by;
        self.options.direction = direction;
        self.rebuild_display();
    }
}
