//! One lock and one RAII guard for environment mutation inside the lib's test
//! binary.
//!
//! `setenv` is not thread-safe at the libc level, so every variable this
//! binary's tests change is changed under this one lock: two independent locks
//! over one process-global race each other and every `env::var` in the binary.
//!
//! The guard also **restores on unwind**. With `set_var`, the body, then
//! `remove_var`, a panicking test skips the reset, and the next test in the
//! binary inherits a deleted tempdir as its data directory.
//!
//! ## Lock order
//!
//! [`ENV_LOCK`] is taken **first**. A test that also needs
//! [`crate::util::interrupt::TEST_LOCK`] (the process-global interrupt flag)
//! takes it afterwards, never the other way round. The same note is on that
//! lock.

// Which methods are live depends on the profile: `trace`'s tests are
// `#[cfg(debug_assertions)]` (the tracer is compiled out of release), so
// `also_remove` has no caller in a release test build. That is the guarantee,
// not a gap — same reasoning as `tests/common/mod.rs`.
#![allow(dead_code)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use tempfile::TempDir;

/// The one lock over process environment mutation in this binary.
pub static ENV_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this thread holds an [`EnvGuard`]. The environment is the
    /// process's, so a data directory a guard points at is visible to every
    /// test running beside it; state that must stay one test's own (the
    /// records index) is read only by the thread that set it.
    static HOLDS_GUARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether this thread holds the [`EnvGuard`] now in force.
pub fn holds_guard() -> bool {
    HOLDS_GUARD.with(|holds| holds.get())
}

/// Whether this thread may reach the data dir: it holds the guard, and the
/// guard has pointed `FASTF_INSTALL_DIR` at a sandbox.
///
/// **The one gate every writer into the data dir asks in a test build.**
/// Asking the environment alone lets every thread in the binary through while
/// any one test is sandboxed: a line another test writes lands in that
/// sandbox, even while it is being removed, and makes it again in the
/// builder's temporary folder. Asking the guard alone lets a guard that sets
/// only other variables reach the developer's own data dir.
pub fn owns_the_data_dir() -> bool {
    holds_guard() && std::env::var_os("FASTF_INSTALL_DIR").is_some()
}

/// Holds [`ENV_LOCK`] and restores every variable it changed when dropped —
/// including on unwind, which is the point.
pub struct EnvGuard {
    _lock: MutexGuard<'static, ()>,
    /// `None` means the variable was unset before, so restoring means removing.
    previous: HashMap<String, Option<OsString>>,
}

impl EnvGuard {
    /// Take the lock and set `vars`, remembering what was there before.
    pub fn set(vars: &[(&str, &Path)]) -> Self {
        let lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut previous = HashMap::new();
        for (name, value) in vars {
            previous.insert((*name).to_string(), std::env::var_os(name));
            // SAFETY: `ENV_LOCK` is held, and it is the only lock in this
            // binary under which the environment is mutated.
            unsafe { std::env::set_var(name, value) };
        }
        HOLDS_GUARD.with(|holds| holds.set(true));
        Self {
            _lock: lock,
            previous,
        }
    }

    /// A guard with the data directory and the home directory pointed at a
    /// fresh tempdir.
    ///
    /// `HOME` is not optional. An unconfigured `base_dir` falls back to the home
    /// directory, so a test that redirects only `FASTF_INSTALL_DIR` scans the
    /// developer's real home and self-heals the counter from their real
    /// projects. `USERPROFILE` is the same variable on Windows.
    ///
    /// Returns the `TempDir` too: dropping it removes the sandbox, so the caller
    /// must keep it alive for as long as the guard.
    pub fn sandbox() -> (Self, TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().to_path_buf();
        let guard = Self::set(&[
            ("FASTF_INSTALL_DIR", &path),
            ("HOME", &path),
            ("USERPROFILE", &path),
        ]);
        (guard, dir)
    }

    /// Set one more variable under the guard already held, restored with it.
    pub fn also_set(&mut self, name: &str, value: &str) {
        self.previous
            .entry(name.to_string())
            .or_insert_with(|| std::env::var_os(name));
        // SAFETY: this guard holds `ENV_LOCK`.
        unsafe { std::env::set_var(name, value) };
    }

    /// Remove a variable under the guard already held, restored with it.
    pub fn also_remove(&mut self, name: &str) {
        self.previous
            .entry(name.to_string())
            .or_insert_with(|| std::env::var_os(name));
        // SAFETY: this guard holds `ENV_LOCK`.
        unsafe { std::env::remove_var(name) };
    }
}

/// A temporary folder a test writes a program or a library into and then
/// runs or loads it from: beside the test binary, never in the builder's
/// temporary folder, which may be mounted `noexec`, as hardening guides
/// advise, where nothing written can be started.
pub fn programs_dir() -> TempDir {
    let exe = std::env::current_exe().expect("the test binary's path");
    let beside = exe.parent().expect("the test binary's folder");
    tempfile::Builder::new()
        .prefix(".programs")
        .tempdir_in(beside)
        .expect("a folder beside the test binary")
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        HOLDS_GUARD.with(|holds| holds.set(false));
        for (name, value) in self.previous.drain() {
            match value {
                // SAFETY: the lock is held until this guard finishes dropping.
                Some(previous) => unsafe { std::env::set_var(&name, previous) },
                // SAFETY: the same lock.
                None => unsafe { std::env::remove_var(&name) },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guard's whole reason for existing: a unit test that reaches
    /// `DataLock` must lock the sandbox, not the developer's real data
    /// directory, or `cargo test` blocks a `fastf` running in another terminal
    /// for the full 30-second timeout — and leaves a `.fastf.lock` behind in
    /// their config directory.
    #[test]
    fn a_sandbox_guard_moves_the_data_lock_into_its_tempdir() {
        let (_guard, dir) = EnvGuard::sandbox();
        let lock = crate::util::lockfile::lock_path();
        assert!(
            lock.starts_with(dir.path()),
            "the lock is at {} rather than under {}",
            lock.display(),
            dir.path().display()
        );
    }

    /// The guard restores on **unwind**, not merely on a clean return: a
    /// panicking test that skipped the reset would leave the next test in the
    /// binary a deleted tempdir as its data directory.
    ///
    /// Guards do not nest: `ENV_LOCK` is a plain `Mutex`, and taking it twice on
    /// one thread deadlocks. One guard per test, always.
    #[test]
    fn the_previous_value_comes_back_including_on_unwind() {
        const NAME: &str = "FASTF_TEST_ENV_GUARD_FIXTURE";

        let panicked = std::panic::catch_unwind(|| {
            let mut guard = EnvGuard::set(&[]);
            guard.also_set(NAME, "shadowed");
            assert_eq!(std::env::var(NAME).unwrap(), "shadowed");
            panic!("the body of a test that fails");
        });
        assert!(panicked.is_err(), "the fixture must actually panic");

        // Unwinding dropped the guard, which released the lock (poisoned, which
        // `EnvGuard::set` tolerates) and put the environment back.
        let _guard = EnvGuard::set(&[]);
        assert!(
            std::env::var_os(NAME).is_none(),
            "a variable unset before the guard must be unset after it"
        );
    }
}
