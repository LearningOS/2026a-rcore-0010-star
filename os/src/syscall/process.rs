//! Process management syscalls
use crate::task::{change_program_brk, exit_current_and_run_next, suspend_current_and_run_next};

#[repr(C)]
#[derive(Debug)]
pub struct TimeVal {
    pub sec: usize,
    pub usec: usize,
}

/// task exits and submit an exit code
pub fn sys_exit(_exit_code: i32) -> ! {
    trace!("kernel: sys_exit");
    exit_current_and_run_next();
    panic!("Unreachable in sys_exit!");
}

/// current task gives up resources for other tasks
pub fn sys_yield() -> isize {
    trace!("kernel: sys_yield");
    suspend_current_and_run_next();
    0
}

/// Copy seconds and microseconds to the caller, including across page boundaries.
pub fn sys_get_time(ts: *mut TimeVal, _tz: usize) -> isize {
    let us = crate::timer::get_time_us();
    let time = TimeVal {
        sec: us / 1_000_000,
        usec: us % 1_000_000,
    };
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&time.sec.to_ne_bytes());
    bytes[8..].copy_from_slice(&time.usec.to_ne_bytes());
    with_memory(|m| m.copy_out(ts as usize, &bytes)).map_or(-1, |_| 0)
}

// LearningOS rCore-Tutorial-Guide ch3 and test cases: per-task syscall accounting and byte access.
// ChatGPT assisted with implementation and testing.
/// Access a user byte with page permission checks, or read the task counter.
pub fn sys_trace(request: usize, id: usize, data: usize) -> isize {
    match request {
        0 => with_memory(|m| m.read_byte(id)).map_or(-1, isize::from),
        1 => with_memory(|m| m.copy_out(id, &[data as u8])).map_or(-1, |_| 0),
        2 => crate::task::syscall_count(id, false),
        _ => -1,
    }
}

// LearningOS rCore-Tutorial-Guide ch4 and test cases: page permissions and range validation.
// ChatGPT assisted with implementation and testing.
/// Map an unused, page-aligned user range.
pub fn sys_mmap(start: usize, len: usize, prot: usize) -> isize {
    with_memory(|m| m.mmap(start, len, prot)).map_or(-1, |_| 0)
}

/// Unmap only after validating the whole range.
pub fn sys_munmap(start: usize, len: usize) -> isize {
    with_memory(|m| m.munmap(start, len)).map_or(-1, |_| 0)
}
/// change data segment size
pub fn sys_sbrk(size: i32) -> isize {
    trace!("kernel: sys_sbrk");
    if let Some(old_brk) = change_program_brk(size) {
        old_brk as isize
    } else {
        -1
    }
}

pub(super) fn with_memory<R>(f: impl FnOnce(&mut crate::mm::MemorySet) -> R) -> R {
    crate::task::with_current(|task| f(&mut task.memory_set))
}
