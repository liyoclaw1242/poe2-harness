//! UTF-16 conversion (WN4).

/// A NUL-terminated UTF-16 copy of a string.
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text up to the first NUL.
pub fn from_wide(w: &[u16]) -> String {
    let end = w.iter().position(|c| *c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// The file-name part of a full path.
pub fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_round_trip_and_file_name() {
        let w = to_wide("Path 2 戒指");
        assert_eq!(w.last(), Some(&0));
        assert_eq!(from_wide(&w), "Path 2 戒指");
        assert_eq!(from_wide(&[65, 66, 0, 67]), "AB");
        assert_eq!(file_name("C:\\Games\\Tool\\tool.exe"), "tool.exe");
    }
}
