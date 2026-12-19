//! Minimal environment-controlled stderr logging (`MIND_MY_BUSINESS_LOG`).

use std::sync::OnceLock;

fn debug_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("MIND_MY_BUSINESS_LOG")
            .map(|v| {
                let lower = v.to_ascii_lowercase();
                lower.contains("debug") || lower.contains("trace")
            })
            .unwrap_or(false)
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
    fn functions_do_not_panic() {
        debug("test debug");
        // Avoid asserting on env-dependent state; just verify no panic.
        let _ = debug_enabled();
    }
}
