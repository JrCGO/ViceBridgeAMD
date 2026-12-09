//! V20's memory probe switch: lets `hostmem`'s per-pool memory line print on a
//! measured run without needing `DEBUG` in the log level (ADR 0043 / ADR 0050).
//!
//! Behind `LARP_V20_STATS=1`, off by default. Off, [`on`] is `false` and
//! `hostmem::second` keeps its own gate: the line prints only under
//! `tracing::enabled!(DEBUG)`, exactly as before. On, `second` runs at its
//! own cadence (30 s, or immediately on crossing the VRAM budget) and the line
//! prints at INFO with both Private Commit (`PagefileUsage`) and Private
//! Working Set (`PrivateWorkingSetSize`) alongside the per-pool VRAM/RAM split.

use std::ffi::OsStr;
use std::sync::OnceLock;

/// The switch that turns the probe on.
pub const SWITCH: &str = "LARP_V20_STATS";

/// Whether the probe is on.
#[inline]
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| switch_is_on(std::env::var_os(SWITCH).as_deref()))
}

fn switch_is_on(value: Option<&OsStr>) -> bool {
    value.and_then(|v| v.to_str()).map(str::trim) == Some("1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_is_on_only_for_one() {
        assert!(!switch_is_on(None));
        assert!(!switch_is_on(Some(OsStr::new("0"))));
        assert!(!switch_is_on(Some(OsStr::new("on"))));
        assert!(!switch_is_on(Some(OsStr::new(""))));
        assert!(switch_is_on(Some(OsStr::new("1"))));
        assert!(switch_is_on(Some(OsStr::new(" 1 "))));
    }
}
