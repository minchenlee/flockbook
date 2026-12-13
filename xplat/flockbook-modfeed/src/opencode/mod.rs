//! OpenCode session discovery and SQLite mirror (`opencode.db` -> append-only JSONL mirror).

pub mod db;
pub mod mirror;
pub mod pick;
#[cfg(test)]
pub(crate) mod testdb;

fn next_env_key_offset(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b' ' {
            continue;
        }
        let mut j = i + 1;
        if j >= bytes.len() || !(bytes[j].is_ascii_alphabetic() || bytes[j] == b'_') {
            continue;
        }
        j += 1;
        while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
            j += 1;
        }
        if j < bytes.len() && bytes[j] == b'=' {
            return Some(i);
        }
    }
    None
}

/// Reads the LAST occurrence of `key=val` in `ps -E` / `/proc` `line` (argv comes first, env comes last).
pub fn env_value_last(proc_line: &str, key: &str) -> Option<String> {
    let s = format!(" {proc_line} ");
    let needle = format!(" {key}=");
    let at = s.rfind(&needle)? + needle.len();
    let rest = &s[at..];
    let end = next_env_key_offset(rest).unwrap_or(rest.len());
    Some(rest[..end].trim_end().to_string()).filter(|v| !v.is_empty())
}
