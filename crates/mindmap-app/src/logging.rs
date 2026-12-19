//! Minimal environment-controlled stderr logging (`MIND_MY_BUSINESS_LOG`).

use std::sync::OnceLock;

const LOG_ENV: &str = "MIND_MY_BUSINESS_LOG";

fn debug_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| debug_requested(std::env::var(LOG_ENV).ok().as_deref()))
}

/// True when the log setting asks for debug (or more verbose) output.
fn debug_requested(setting: Option<&str>) -> bool {
    setting.is_some_and(|value| {
        let lower = value.to_ascii_lowercase();
        lower.contains("debug") || lower.contains("trace")
    })
}

pub fn debug(message: impl AsRef<str>) {
    if debug_enabled() {
        eprintln!("[debug] {}", message.as_ref());
    }
}

pub fn warn(message: impl AsRef<str>) {
    eprintln!("[warn] {}", message.as_ref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_level_parsing() {
        assert!(!debug_requested(None));
        assert!(!debug_requested(Some("")));
        assert!(!debug_requested(Some("warn")));
        assert!(debug_requested(Some("debug")));
        assert!(debug_requested(Some("DEBUG")));
        assert!(debug_requested(Some("trace")));
        assert!(debug_requested(Some("mind_my_business=debug")));
    }
}
