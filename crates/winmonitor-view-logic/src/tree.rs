//! 进程树：按 `parent_pid` 还原父子层级，产出带缩进深度的显示顺序。
//!
//! 树只存下标，不复制行数据。孤儿进程（父进程已退出）归入根层，
//! 父子关系成环时断开成环的那一条边，保证结构始终是森林。

use std::collections::{HashMap, HashSet};

use winmonitor_core::ProcessRow;

use crate::sort::{compare_rows, matches_filter, ViewOptions};

/// 树形视图中的一行：快照下标 + 缩进深度（根为 0）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeEntry {
    pub index: usize,
    pub depth: u32,
}

/// 解析出的父子结构。
struct Forest {
    /// 每个下标的父下标；根为 `None`。
    parent: Vec<Option<usize>>,
    /// 每个下标的子下标，已按 `options` 排序。
    children: Vec<Vec<usize>>,
    /// 根下标，已按 `options` 排序。
    roots: Vec<usize>,
}

/// 还原父子关系。成环时把成环的节点提升为根，避免无限递归。
fn build_forest(rows: &[ProcessRow], options: &ViewOptions) -> Forest {
    let index_by_pid: HashMap<u32, usize> = {
        let mut map = HashMap::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            // PID 理论上不重复；真重复时保留先出现的那个。
            map.entry(row.pid).or_insert(index);
        }
        map
    };

    let mut parent: Vec<Option<usize>> = vec![None; rows.len()];

    for (index, row) in rows.iter().enumerate() {
        let Some(parent_pid) = row.parent_pid else {
            continue;
        };
        // 父进程不在快照里（已退出），或自指，都归入根层。
        let Some(&parent_index) = index_by_pid.get(&parent_pid) else {
            continue;
        };
        if parent_index == index {
            continue;
        }
        // 沿父链向上走，若回到自己说明成环，断开这一条边。
        if creates_cycle(&parent, rows, &index_by_pid, index, parent_index) {
            continue;
        }
        parent[index] = Some(parent_index);
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (index, parent_index) in parent.iter().enumerate() {
        match parent_index {
            Some(p) => children[*p].push(index),
            None => roots.push(index),
        }
    }

    let comparator = |&a: &usize, &b: &usize| compare_rows(&rows[a], &rows[b], options);
    roots.sort_by(comparator);
    for list in &mut children {
        list.sort_by(comparator);
    }

    Forest {
        parent,
        children,
        roots,
    }
}

/// 从 `candidate_parent` 沿已解析的父链向上走，看是否会回到 `index`。
fn creates_cycle(
    parent: &[Option<usize>],
    rows: &[ProcessRow],
    index_by_pid: &HashMap<u32, usize>,
    index: usize,
    candidate_parent: usize,
) -> bool {
    let mut seen: HashSet<usize> = HashSet::new();
    seen.insert(index);

    let mut current = Some(candidate_parent);
    while let Some(node) = current {
        if !seen.insert(node) {
            // 链上出现重复节点：要么回到 index，要么自成环，两种都不能接。
            return true;
        }
        // 父链上尚未解析的节点要按原始 parent_pid 继续追，
        // 否则环形会被漏判。
        current = match parent[node] {
            Some(resolved) => Some(resolved),
            None => rows[node]
                .parent_pid
                .and_then(|pid| index_by_pid.get(&pid).copied())
                .filter(|&next| next != node),
        };
    }
    false
}

/// 计算筛选后需要保留的下标。
///
/// 命中行本身、它的祖先（保住树路径）、它的后代（Argus 的行为：搜进程名带出子进程）
/// 都保留。
fn kept_indices(rows: &[ProcessRow], forest: &Forest, options: &ViewOptions) -> HashSet<usize> {
    let mut kept: HashSet<usize> = HashSet::new();

    for (index, row) in rows.iter().enumerate() {
        if !matches_filter(row, options) {
            continue;
        }
        kept.insert(index);

        // 向上：保住到根的路径。
        let mut current = forest.parent[index];
        while let Some(node) = current {
            if !kept.insert(node) {
                break;
            }
            current = forest.parent[node];
        }

        // 向下：带出全部后代。
        let mut stack: Vec<usize> = forest.children[index].clone();
        while let Some(node) = stack.pop() {
            if kept.insert(node) {
                stack.extend_from_slice(&forest.children[node]);
            }
        }
    }

    kept
}

/// 产出树形显示顺序：先序遍历，同层按 `options` 排序。
///
/// 筛选非空时，命中行连同其祖先与后代一起显示；筛选为空时显示全部。
pub fn tree_entries(rows: &[ProcessRow], options: &ViewOptions) -> Vec<TreeEntry> {
    let forest = build_forest(rows, options);
    let kept = kept_indices(rows, &forest, options);

    let mut entries: Vec<TreeEntry> = Vec::with_capacity(rows.len());

    // 用显式栈做先序遍历，避免深树把调用栈撑爆。
    let mut stack: Vec<(usize, u32)> = forest.roots.iter().rev().map(|&index| (index, 0)).collect();

    while let Some((index, depth)) = stack.pop() {
        if !kept.contains(&index) {
            continue;
        }
        entries.push(TreeEntry { index, depth });

        // 子节点倒序入栈，出栈时才是正序。
        for &child in forest.children[index].iter().rev() {
            stack.push((child, depth + 1));
        }
    }

    entries
}

/// 收集一棵子树的全部下标（先序，含 `root` 自身）。
///
/// 结束进程树时用它确定目标集合。
pub fn subtree_indices(rows: &[ProcessRow], root: usize, options: &ViewOptions) -> Vec<usize> {
    let forest = build_forest(rows, options);

    let mut collected: Vec<usize> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut stack: Vec<usize> = vec![root];

    while let Some(index) = stack.pop() {
        if !seen.insert(index) {
            continue;
        }
        collected.push(index);
        stack.extend_from_slice(&forest.children[index]);
    }

    collected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sort::{SortColumn, SortDirection};
    use crate::test_support::{child, row};

    fn by_cpu_desc() -> ViewOptions {
        ViewOptions {
            sort_by: SortColumn::Cpu,
            direction: SortDirection::Descending,
            filter: String::new(),
        }
    }

    fn pids(entries: &[TreeEntry], rows: &[ProcessRow]) -> Vec<(u32, u32)> {
        entries
            .iter()
            .map(|e| (rows[e.index].pid, e.depth))
            .collect()
    }

    #[test]
    fn flat_rows_are_all_roots_at_depth_zero() {
        let rows = vec![row(1, "a", 0.0, 0), row(2, "b", 0.0, 0)];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(pids(&entries, &rows), vec![(1, 0), (2, 0)]);
    }

    #[test]
    fn children_are_nested_under_parent() {
        let rows = vec![
            row(1, "parent", 0.0, 0),
            child(2, 1, "child-a", 0.0, 0),
            child(3, 1, "child-b", 0.0, 0),
        ];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(pids(&entries, &rows), vec![(1, 0), (2, 1), (3, 1)]);
    }

    #[test]
    fn deep_chain_gets_increasing_depth() {
        let rows = vec![
            row(1, "a", 0.0, 0),
            child(2, 1, "b", 0.0, 0),
            child(3, 2, "c", 0.0, 0),
            child(4, 3, "d", 0.0, 0),
        ];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(pids(&entries, &rows), vec![(1, 0), (2, 1), (3, 2), (4, 3)]);
    }

    #[test]
    fn orphan_process_becomes_root() {
        // 父进程 99 不在快照里。
        let rows = vec![child(1, 99, "orphan", 0.0, 0), row(2, "normal", 0.0, 0)];
        let entries = tree_entries(&rows, &by_cpu_desc());
        let depths: Vec<u32> = entries.iter().map(|e| e.depth).collect();
        assert_eq!(depths, vec![0, 0]);
    }

    #[test]
    fn self_referencing_parent_becomes_root() {
        let rows = vec![child(1, 1, "self", 0.0, 0)];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(pids(&entries, &rows), vec![(1, 0)]);
    }

    #[test]
    fn two_node_cycle_is_broken_without_hanging() {
        // 1 的父是 2，2 的父是 1。
        let rows = vec![child(1, 2, "a", 0.0, 0), child(2, 1, "b", 0.0, 0)];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(entries.len(), 2, "两个节点都必须出现");
        assert!(entries.iter().all(|e| e.depth == 0), "成环时都应归入根层");
    }

    #[test]
    fn long_cycle_is_broken_without_hanging() {
        // 1 → 2 → 3 → 1
        let rows = vec![
            child(1, 3, "a", 0.0, 0),
            child(2, 1, "b", 0.0, 0),
            child(3, 2, "c", 0.0, 0),
        ];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn siblings_are_sorted_by_options() {
        let rows = vec![
            row(1, "parent", 0.0, 0),
            child(2, 1, "low", 1.0, 0),
            child(3, 1, "high", 9.0, 0),
        ];
        let entries = tree_entries(&rows, &by_cpu_desc());
        // 父在前，两个子按 CPU 降序。
        assert_eq!(pids(&entries, &rows), vec![(1, 0), (3, 1), (2, 1)]);
    }

    #[test]
    fn roots_are_sorted_by_options() {
        let rows = vec![row(1, "low", 1.0, 0), row(2, "high", 9.0, 0)];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(pids(&entries, &rows), vec![(2, 0), (1, 0)]);
    }

    #[test]
    fn filter_keeps_matched_row_with_ancestors_and_descendants() {
        let rows = vec![
            row(1, "root", 0.0, 0),
            child(2, 1, "target", 0.0, 0),
            child(3, 2, "target-child", 0.0, 0),
            child(4, 1, "unrelated", 0.0, 0),
        ];
        let options = ViewOptions {
            filter: "target".to_string(),
            ..by_cpu_desc()
        };
        let entries = tree_entries(&rows, &options);
        let kept: Vec<u32> = entries.iter().map(|e| rows[e.index].pid).collect();
        // root 作为祖先保留，target-child 作为后代保留，unrelated 剔除。
        assert_eq!(kept, vec![1, 2, 3]);
    }

    #[test]
    fn filter_matching_nothing_yields_empty_tree() {
        let rows = vec![row(1, "a", 0.0, 0), child(2, 1, "b", 0.0, 0)];
        let options = ViewOptions {
            filter: "zzz-nope".to_string(),
            ..by_cpu_desc()
        };
        assert!(tree_entries(&rows, &options).is_empty());
    }

    #[test]
    fn empty_filter_keeps_whole_tree() {
        let rows = vec![row(1, "a", 0.0, 0), child(2, 1, "b", 0.0, 0)];
        let options = ViewOptions {
            filter: "  ".to_string(),
            ..by_cpu_desc()
        };
        assert_eq!(tree_entries(&rows, &options).len(), 2);
    }

    #[test]
    fn subtree_collects_root_and_all_descendants() {
        let rows = vec![
            row(1, "root", 0.0, 0),
            child(2, 1, "a", 0.0, 0),
            child(3, 2, "b", 0.0, 0),
            child(4, 1, "c", 0.0, 0),
            row(5, "other", 0.0, 0),
        ];
        let mut collected = subtree_indices(&rows, 0, &by_cpu_desc());
        collected.sort_unstable();
        assert_eq!(collected, vec![0, 1, 2, 3]);
    }

    #[test]
    fn subtree_of_leaf_is_just_itself() {
        let rows = vec![row(1, "root", 0.0, 0), child(2, 1, "leaf", 0.0, 0)];
        assert_eq!(subtree_indices(&rows, 1, &by_cpu_desc()), vec![1]);
    }

    #[test]
    fn subtree_terminates_on_cyclic_input() {
        let rows = vec![child(1, 2, "a", 0.0, 0), child(2, 1, "b", 0.0, 0)];
        let collected = subtree_indices(&rows, 0, &by_cpu_desc());
        assert!(collected.len() <= rows.len());
    }

    #[test]
    fn duplicate_pids_do_not_duplicate_rows() {
        // 理论上 PID 唯一；万一重复也不能让同一行出现两次。
        let rows = vec![row(1, "a", 0.0, 0), row(1, "b", 0.0, 0)];
        let entries = tree_entries(&rows, &by_cpu_desc());
        assert_eq!(entries.len(), 2);
    }
}
