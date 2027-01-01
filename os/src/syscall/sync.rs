use crate::sync::{Condvar, Mutex, MutexBlocking, MutexSpin, Semaphore};
use crate::task::{block_current_and_run_next, current_process, current_task};
use crate::timer::{add_timer, get_time_ms};
use alloc::sync::Arc;
/// sleep syscall
pub fn sys_sleep(ms: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_sleep",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let expire_ms = get_time_ms() + ms;
    let task = current_task().unwrap();
    add_timer(expire_ms, task);
    block_current_and_run_next();
    0
}
/// mutex create syscall
pub fn sys_mutex_create(blocking: bool) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_mutex_create",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let mutex: Option<Arc<dyn Mutex>> = if !blocking {
        Some(Arc::new(MutexSpin::new()))
    } else {
        Some(Arc::new(MutexBlocking::new()))
    };
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .mutex_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.mutex_list[id] = mutex;
        id as isize
    } else {
        process_inner.mutex_list.push(mutex);
        process_inner.mutex_list.len() as isize - 1
    };
    process_inner.locks.register(id as usize, 1);
    id
}
/// Refuse a deadlocking request before the primitive queues the task.
pub fn sys_mutex_lock(id: usize) -> isize {
    let tid = super::thread::sys_gettid() as usize;
    let resource = {
        let process = current_process();
        let mut pcb = process.inner_exclusive_access();
        let Some(obj) = pcb.mutex_list.get(id).and_then(Clone::clone) else {
            return -1;
        };
        let detect = pcb.detect_deadlock;
        if !pcb.locks.request(tid, id, detect) {
            return -0xdead;
        }
        obj
    };
    resource.lock();
    current_process()
        .inner_exclusive_access()
        .locks
        .acquired(tid, id);
    0
}
/// Account for a direct handoff when a blocked thread is awakened.
pub fn sys_mutex_unlock(id: usize) -> isize {
    let tid = super::thread::sys_gettid() as usize;
    let process = current_process();
    let mut pcb = process.inner_exclusive_access();
    let Some(obj) = pcb.mutex_list.get(id).and_then(Clone::clone) else {
        return -1;
    };
    let waking = obj.unlock();
    pcb.locks.release(tid, id, waking);
    0
}
/// semaphore create syscall
pub fn sys_semaphore_create(res_count: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_semaphore_create",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .semaphore_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.semaphore_list[id] = Some(Arc::new(Semaphore::new(res_count)));
        id
    } else {
        process_inner
            .semaphore_list
            .push(Some(Arc::new(Semaphore::new(res_count))));
        process_inner.semaphore_list.len() - 1
    };
    process_inner.permits.register(id, res_count);
    id as isize
}
/// Account for a direct handoff when a blocked thread is awakened.
pub fn sys_semaphore_up(id: usize) -> isize {
    let tid = super::thread::sys_gettid() as usize;
    let process = current_process();
    let mut pcb = process.inner_exclusive_access();
    let Some(obj) = pcb.semaphore_list.get(id).and_then(Clone::clone) else {
        return -1;
    };
    let waking = obj.up();
    pcb.permits.release(tid, id, waking);
    0
}
/// Refuse a deadlocking request before the primitive queues the task.
pub fn sys_semaphore_down(id: usize) -> isize {
    let tid = super::thread::sys_gettid() as usize;
    let resource = {
        let process = current_process();
        let mut pcb = process.inner_exclusive_access();
        let Some(obj) = pcb.semaphore_list.get(id).and_then(Clone::clone) else {
            return -1;
        };
        let detect = pcb.detect_deadlock;
        if !pcb.permits.request(tid, id, detect) {
            return -0xdead;
        }
        obj
    };
    resource.down();
    current_process()
        .inner_exclusive_access()
        .permits
        .acquired(tid, id);
    0
}
/// condvar create syscall
pub fn sys_condvar_create() -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_condvar_create",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let mut process_inner = process.inner_exclusive_access();
    let id = if let Some(id) = process_inner
        .condvar_list
        .iter()
        .enumerate()
        .find(|(_, item)| item.is_none())
        .map(|(id, _)| id)
    {
        process_inner.condvar_list[id] = Some(Arc::new(Condvar::new()));
        id
    } else {
        process_inner
            .condvar_list
            .push(Some(Arc::new(Condvar::new())));
        process_inner.condvar_list.len() - 1
    };
    id as isize
}
/// condvar signal syscall
pub fn sys_condvar_signal(condvar_id: usize) -> isize {
    trace!(
        "kernel:pid[{}] tid[{}] sys_condvar_signal",
        current_task().unwrap().process.upgrade().unwrap().getpid(),
        current_task()
            .unwrap()
            .inner_exclusive_access()
            .res
            .as_ref()
            .unwrap()
            .tid
    );
    let process = current_process();
    let process_inner = process.inner_exclusive_access();
    let condvar = Arc::clone(process_inner.condvar_list[condvar_id].as_ref().unwrap());
    drop(process_inner);
    condvar.signal();
    0
}
/// Release and reacquire via the same accounting path as explicit locking.
pub fn sys_condvar_wait(condvar_id: usize, mutex_id: usize) -> isize {
    let Some(cond) = current_process()
        .inner_exclusive_access()
        .condvar_list
        .get(condvar_id)
        .and_then(Clone::clone)
    else {
        return -1;
    };
    if sys_mutex_unlock(mutex_id) != 0 {
        return -1;
    }
    cond.wait();
    sys_mutex_lock(mutex_id)
}
// LearningOS rCore-Tutorial-Guide ch8 and test cases: deadlock detection and wakeup accounting.
// ChatGPT assisted with implementation and testing.
/// Toggle deadlock detection for this process only.
pub fn sys_enable_deadlock_detect(enabled: usize) -> isize {
    if enabled > 1 {
        return -1;
    }
    current_process().inner_exclusive_access().detect_deadlock = enabled == 1;
    0
}
