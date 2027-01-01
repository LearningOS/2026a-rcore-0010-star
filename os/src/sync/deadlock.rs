//! 进程内的资源分配表。互斥锁和信号量各使用一张表，互不混用编号。

use alloc::{collections::BTreeMap, vec::Vec};
type ThreadId = usize;

#[derive(Default)]
struct Row {
    /// Allocation 的一行，未创建的列视为零。
    held: Vec<usize>,
    /// 一次阻塞调用只请求一个单位，因此 Need 一行至多有一个非零元素。
    waiting: Option<usize>,
}

#[derive(Default)]
pub(crate) struct ResourceTable {
    available: Vec<usize>,
    rows: BTreeMap<ThreadId, Row>,
}

impl ResourceTable {
    pub(crate) fn register(&mut self, id: usize, count: usize) {
        if id >= self.available.len() {
            self.available.resize(id + 1, 0);
        }
        self.available[id] = count;
    }

    /// 在修改真实等待队列之前检查请求。即使关闭检测也记账，保证中途开启时状态正确。
    pub(crate) fn request(&mut self, tid: ThreadId, id: usize, detect: bool) -> bool {
        self.rows.entry(tid).or_default().waiting = Some(id);
        if detect && self.available[id] == 0 && !self.is_safe() {
            self.rows.get_mut(&tid).unwrap().waiting = None;
            return false;
        }
        true
    }

    // A blocking primitive may have handed ownership to this thread
    // already. Only a direct acquisition consumes a free unit.
    pub(crate) fn acquired(&mut self, tid: ThreadId, id: usize) {
        if self.rows[&tid].waiting.is_some() {
            self.available[id] -= 1;
            self.grant(tid, id);
        }
    }

    fn grant(&mut self, tid: ThreadId, id: usize) {
        let row = self.rows.entry(tid).or_default();
        row.waiting = None;
        if row.held.len() <= id {
            row.held.resize(id + 1, 0);
        }
        row.held[id] += 1;
    }

    pub(crate) fn release(&mut self, tid: ThreadId, id: usize, waking: Option<ThreadId>) {
        // 信号量允许未执行过 down 的线程执行 up（例如生产者通知消费者）。
        if let Some(count) = self.rows.get_mut(&tid).and_then(|row| row.held.get_mut(id)) {
            *count = count.saturating_sub(1);
        }
        if let Some(next) = waking {
            self.grant(next, id);
        } else {
            self.available[id] += 1;
        }
    }

    pub(crate) fn forget(&mut self, tid: ThreadId) {
        // 退出不等于 unlock/up，不能在检测表中凭空增加可用资源。
        self.rows.remove(&tid);
    }

    fn is_safe(&self) -> bool {
        let mut work = self.available.clone();
        // pending 只保留 Finish 为 false 的线程。模拟完成不改变真实资源状态。
        let mut pending: Vec<_> = self.rows.values().collect();
        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|row| {
                if row.waiting.is_some_and(|id| work[id] == 0) {
                    return true;
                }
                for (free, held) in work.iter_mut().zip(&row.held) {
                    *free += held;
                }
                false
            });
            if pending.len() == before {
                return false;
            }
        }
        true
    }
}
