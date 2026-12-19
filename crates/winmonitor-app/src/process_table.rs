//! 进程表的 delegate：持有当前快照与可见行索引。
//!
//! 可见行只存索引，不克隆进程行；表格只为可见范围调用 `render_td`。

use std::sync::Arc;

use gpui_kit::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui_kit::*;

use winmonitor_core::Snapshot;
use winmonitor_view_logic::{
    format_bytes, format_rate, visible_indices, SortColumn, SortDirection, ViewOptions,
};

pub struct ProcessTable {
    snapshot: Arc<Snapshot>,
    options: ViewOptions,
    /// 可见行在 `snapshot.processes` 中的下标，已按当前条件排序。
    visible: Vec<usize>,
    columns: Vec<Column>,
}

impl ProcessTable {
    pub fn new() -> Self {
        Self {
            snapshot: Snapshot::empty(),
            options: ViewOptions::default(),
            visible: Vec::new(),
            columns: vec![
                Column::new("name", "名称").width(220.).sortable(),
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

    /// 换上新快照并重建可见行。
    pub fn set_snapshot(&mut self, snapshot: Arc<Snapshot>) {
        self.snapshot = snapshot;
        self.rebuild_visible();
    }

    fn rebuild_visible(&mut self) {
        self.visible = visible_indices(&self.snapshot.processes, &self.options);
    }

    fn cell_text(&self, row_ix: usize, col_ix: usize) -> String {
        let Some(&index) = self.visible.get(row_ix) else {
            return String::new();
        };
        let Some(row) = self.snapshot.processes.get(index) else {
            return String::new();
        };
        let Some(column) = self.columns.get(col_ix) else {
            return String::new();
        };

        match column.key.as_ref() {
            "name" => row.name.clone(),
            "pid" => row.pid.to_string(),
            "cpu" => format!("{:.1}", row.cpu_percent),
            "memory" => format_bytes(row.memory_bytes),
            "disk_read" => format_rate(row.disk_read_bps),
            "disk_write" => format_rate(row.disk_write_bps),
            _ => String::new(),
        }
    }
}

impl TableDelegate for ProcessTable {
    fn columns_count(&self, _cx: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.visible.len()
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
            // 未排序时回到默认：CPU 降序。
            ColumnSort::Default => {
                self.options = ViewOptions::default();
                self.rebuild_visible();
                return;
            }
        };

        self.options.sort_by = sort_by;
        self.options.direction = direction;
        self.rebuild_visible();
    }
}
