//! What the app costs: its memory, as Task Manager counts it.

/// Bytes of memory that are this process's alone, and in use: Task Manager's *Memory*.
#[cfg(windows)]
pub fn memory() -> Option<u64> {
    use windows::Win32::System::{
        ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
        },
        Threading::GetCurrentProcess,
    };
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&counters) as u32;
    // SAFETY: `counters` is as large as it's said to be, and begins as the shorter struct does.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    }
    .ok()?;
    Some(match counters.PrivateWorkingSetSize {
        // Windows before 22H2 doesn't fill it in.
        0 => counters.PrivateUsage as u64,
        bytes => bytes as u64,
    })
}

#[cfg(not(windows))]
pub fn memory() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let anonymous = status
        .lines()
        .find_map(|line| line.strip_prefix("RssAnon:"))?;
    let kilobytes: u64 = anonymous.split_whitespace().next()?.parse().ok()?;
    Some(kilobytes * 1024)
}

pub fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1 << 20))
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_its_own_memory() {
        let bytes = super::memory().unwrap();
        assert!((1 << 16..1 << 34).contains(&bytes), "{bytes}");
    }
}
