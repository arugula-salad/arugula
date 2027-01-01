//! First run v2's switch (Arugula #2448): whether this machine's first run
//! is the new one (an account made in the desktop app, then the chief of
//! staff full screen) or today's (setup, then Your work). It's off for
//! everyone; the new flow is built behind it, one small PR at a time, and
//! today's run doesn't change while it's off (docs/first-run-v2.md).
//!
//! - **It's a file in the state dir,** [`FILE`], empty, as the `labs`
//!   file of #385 was: there or not. `touch` turns it on, `rm` off. It can
//!   be there before anything is installed (the state dir made by hand),
//!   so a fresh machine's first launch already sees it, before there's an
//!   account to push a flag to.
//! - **It isn't a flag in `flags.json`.** A flag is listed in Developer
//!   settings, and `labs` there turns every flag on, so any Labs machine
//!   would get the new run; making `flags.json` also unlocks Developer
//!   settings ([`crate::flags::unlocked`]). Nobody is offered this: it's
//!   for rehearsals and the CI test (#2454).
//! - **One check,** [`v2`], read on every call as the flags are. The
//!   desktop app reads it (its setup page runs before there's a daemon to
//!   ask) and tells every page in its windows, the daemon's and the
//!   platform's, as `__arugulaApp.firstRunV2`, which the web reads
//!   (`web/src/shared/first-run.ts`). A plain browser never hears it.

use std::path::Path;

/// The file in the state dir whose presence turns First run v2 on.
pub const FILE: &str = "first-run-v2";

/// Whether First run v2 is on in `state_dir`: its [`FILE`] is there.
pub fn v2(state_dir: &Path) -> bool {
    state_dir.join(FILE).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_the_switch() {
        let d = std::env::temp_dir().join(format!("arugula-first-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        // No state dir yet (a machine before its first install): off.
        assert!(!v2(&d));
        std::fs::create_dir_all(&d).unwrap();
        assert!(!v2(&d));
        std::fs::write(d.join(FILE), "").unwrap();
        assert!(v2(&d));
        // `labs` in flags.json doesn't turn it on.
        std::fs::remove_file(d.join(FILE)).unwrap();
        std::fs::write(d.join(crate::flags::FILE), r#"{"flags":{"labs":true}}"#).unwrap();
        assert!(!v2(&d));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
