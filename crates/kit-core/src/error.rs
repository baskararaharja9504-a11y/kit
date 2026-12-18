//! Galat satu baris dengan exit code sesuai kontrak (DESIGN.md bagian 3).

use std::fmt;

/// Exit code: 1 salah pakai, 2 input tidak valid, 3 galat internal.
#[derive(Debug)]
pub struct KitError {
    pub code: i32,
    pub msg: String,
}

impl KitError {
    pub fn usage(msg: impl Into<String>) -> Self {
        Self {
            code: 1,
            msg: msg.into(),
        }
    }

    pub fn input(msg: impl Into<String>) -> Self {
        Self {
            code: 2,
            msg: msg.into(),
        }
    }

    pub fn internal(msg: impl Into<String>) -> Self {
        Self {
            code: 3,
            msg: msg.into(),
        }
    }
}

impl fmt::Display for KitError {
    /// Selalu satu baris: hanya baris pertama pesan yang dipakai.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.msg.lines().next().unwrap_or(""))
    }
}

impl std::error::Error for KitError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_follow_contract() {
        assert_eq!(KitError::usage("x").code, 1);
        assert_eq!(KitError::input("x").code, 2);
        assert_eq!(KitError::internal("x").code, 3);
    }

    #[test]
    fn display_is_single_line() {
        let e = KitError::usage("first\nsecond");
        assert_eq!(e.to_string(), "first");
    }
}
