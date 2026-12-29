//! Gives freed memory back to the system.

/// Does it when it is dropped. The allocator of glibc would keep hundreds of
/// megabytes of a network for this process, although nothing uses them.
/// It still keeps up to 64 MB for each thread that ran one.
pub(crate) struct TrimOnDrop;

impl Drop for TrimOnDrop {
    fn drop(&mut self) {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        trim();
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
fn trim() {
    // SAFETY: `malloc_trim` takes no pointer, may be called at any time from any
    // thread, and only returns pages without anything allocated in them.
    unsafe { libc::malloc_trim(0) };
}
