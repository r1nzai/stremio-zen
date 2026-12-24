//! The number OpenSubtitles knows a video file by: its size and what's in its first and last 64 KB.

/// How much of each end counts.
pub const END: u64 = 64 * 1024;

/// None for a file too small to have one.
pub fn of(size: u64, first: &[u8], last: &[u8]) -> Option<String> {
    if size < END * 2 || first.len() as u64 != END || last.len() as u64 != END {
        return None;
    }
    let sum = first
        .as_chunks::<8>()
        .0
        .iter()
        .chain(last.as_chunks::<8>().0)
        .map(|eight| u64::from_le_bytes(*eight))
        .fold(size, u64::wrapping_add);
    Some(format!("{sum:016x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_both_ends_and_the_size() {
        let mut first = vec![0; END as usize];
        first[0] = 2;
        let mut last = vec![0; END as usize];
        last[8] = 1;
        assert_eq!(of(200_000, &first, &last).unwrap(), "0000000000030d43");
        assert_eq!(of(1000, &first, &last), None);
        assert_eq!(of(200_000, &first[1..], &last), None);
    }
}
