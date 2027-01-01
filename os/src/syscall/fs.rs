//! File and filesystem-related syscalls
use crate::fs::{open_file, OpenFlags, Stat};
use crate::mm::{translated_byte_buffer, translated_str, UserBuffer};
use crate::task::{current_task, current_user_token};

pub fn sys_write(fd: usize, buf: *const u8, len: usize) -> isize {
    trace!("kernel:pid[{}] sys_write", current_task().unwrap().pid.0);
    let token = current_user_token();
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if let Some(file) = &inner.fd_table[fd] {
        if !file.writable() {
            return -1;
        }
        let file = file.clone();
        // release current task TCB manually to avoid multi-borrow
        drop(inner);
        file.write(UserBuffer::new(translated_byte_buffer(token, buf, len))) as isize
    } else {
        -1
    }
}

pub fn sys_read(fd: usize, buf: *const u8, len: usize) -> isize {
    trace!("kernel:pid[{}] sys_read", current_task().unwrap().pid.0);
    let token = current_user_token();
    let task = current_task().unwrap();
    let inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if let Some(file) = &inner.fd_table[fd] {
        let file = file.clone();
        if !file.readable() {
            return -1;
        }
        // release current task TCB manually to avoid multi-borrow
        drop(inner);
        trace!("kernel: sys_read .. file.read");
        file.read(UserBuffer::new(translated_byte_buffer(token, buf, len))) as isize
    } else {
        -1
    }
}

pub fn sys_open(path: *const u8, flags: u32) -> isize {
    trace!("kernel:pid[{}] sys_open", current_task().unwrap().pid.0);
    let task = current_task().unwrap();
    let token = current_user_token();
    let path = translated_str(token, path);
    if let Some(inode) = open_file(path.as_str(), OpenFlags::from_bits(flags).unwrap()) {
        let mut inner = task.inner_exclusive_access();
        let fd = inner.alloc_fd();
        inner.fd_table[fd] = Some(inode);
        fd as isize
    } else {
        -1
    }
}

pub fn sys_close(fd: usize) -> isize {
    trace!("kernel:pid[{}] sys_close", current_task().unwrap().pid.0);
    let task = current_task().unwrap();
    let mut inner = task.inner_exclusive_access();
    if fd >= inner.fd_table.len() {
        return -1;
    }
    if inner.fd_table[fd].is_none() {
        return -1;
    }
    inner.fd_table[fd].take();
    0
}

// LearningOS rCore-Tutorial-Guide ch6 and test cases: inode links and file metadata.
// ChatGPT assisted with implementation and testing.
/// Return regular-file metadata in the user Stat layout.
pub fn sys_fstat(fd: usize, st: *mut Stat) -> isize {
    let owner = current_task().unwrap();
    let Some(file) = owner
        .inner_exclusive_access()
        .fd_table
        .get(fd)
        .and_then(Clone::clone)
    else {
        return -1;
    };
    let Some((ino, links)) = file.metadata() else {
        return -1;
    };
    // dev and the reserved tail are zero. Never expose kernel padding.
    let mut bytes = [0u8; core::mem::size_of::<Stat>()];
    bytes[8..16].copy_from_slice(&(ino as u64).to_ne_bytes());
    bytes[16..20].copy_from_slice(&crate::fs::StatMode::FILE.bits().to_ne_bytes());
    bytes[20..24].copy_from_slice(&links.to_ne_bytes());
    super::process::with_memory(|m| m.copy_out(st as usize, &bytes)).map_or(-1, |_| 0)
}

/// Add a second name for a regular file.
pub fn sys_linkat(old: *const u8, new: *const u8) -> isize {
    let (Some(old), Some(new)) =
        super::process::with_memory(|m| (m.read_path(old as usize), m.read_path(new as usize)))
    else {
        return -1;
    };
    crate::fs::link(&old, &new).map_or(-1, |_| 0)
}

/// Remove one directory entry.
pub fn sys_unlinkat(name: *const u8) -> isize {
    let Some(name) = super::process::with_memory(|m| m.read_path(name as usize)) else {
        return -1;
    };
    crate::fs::unlink(&name).map_or(-1, |_| 0)
}
