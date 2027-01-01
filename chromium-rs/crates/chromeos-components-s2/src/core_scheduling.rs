// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/system/core_scheduling.h` and `.cc`.
//!
//! The C++ keeps its results in function-local statics, so they are computed
//! once per process. Here they are computed once per [`CoreScheduling`]
//! value. The system calls (`prctl`, sysfs reads) are behind
//! [`CoreSchedulingSystem`], which the caller supplies; std has no `prctl`.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use chromium_base::feature::{Feature, FeatureList};

/// `kCoreScheduling`. Enabled by default.
pub const CORE_SCHEDULING: Feature = Feature {
    name: "CoreSchedulingEnabled",
    enabled_by_default: true,
};

/// `PR_SET_CORE_SCHED` (a downstream legacy value, from the C++ file).
pub const PR_SET_CORE_SCHED: i32 = 0x200;
/// `PR_SCHED_CORE` and its sub-commands (from the C++ file).
pub const PR_SCHED_CORE: i32 = 62;
pub const PR_SCHED_CORE_GET: u64 = 0;
pub const PR_SCHED_CORE_CREATE: u64 = 1;
pub const PR_SCHED_CORE_SHARE_TO: u64 = 2;
pub const PR_SCHED_CORE_SHARE_FROM: u64 = 3;
pub const PR_SCHED_CORE_MAX: u64 = 4;
/// `PID_T_MAX` (from the C++ file).
pub const PID_T_MAX: u64 = 1 << 30;
/// `enum pid_type` from the C++ file: `PIDTYPE_PID`.
pub const PIDTYPE_PID: u64 = 0;

/// `errno` values, Linux generic numbering (`asm-generic/errno*.h`).
pub const ESRCH: i32 = 3;
pub const ENODEV: i32 = 19;
pub const ERANGE: i32 = 34;

/// The system calls and file reads that core scheduling needs.
pub trait CoreSchedulingSystem {
    /// `prctl(option, args[0], args[1], args[2], args[3])`. On failure, the
    /// `errno` value is the error. The return value of a successful call is
    /// not used by this port.
    fn prctl(&self, option: i32, args: [u64; 4]) -> Result<(), i32>;

    /// `base::PathExists`.
    fn path_exists(&self, path: &str) -> bool;

    /// `base::ReadFileToString`: `None` if the file cannot be read.
    fn read_file(&self, path: &str) -> Option<Vec<u8>>;

    /// `base::SysInfo::NumberOfProcessors()`.
    fn number_of_processors(&self) -> usize;
}

/// Core scheduling functions, with the cached results of the C++ statics.
pub struct CoreScheduling<S> {
    system: S,
    features: FeatureList,
    kernel_support: OnceCell<bool>,
    has_vulns: OnceCell<bool>,
    num_physical_cores: OnceCell<usize>,
}

impl<S: CoreSchedulingSystem> CoreScheduling<S> {
    /// `features` is the feature list that `kCoreScheduling` is read from.
    pub fn new(system: S, features: FeatureList) -> Self {
        Self {
            system,
            features,
            kernel_support: OnceCell::new(),
            has_vulns: OnceCell::new(),
            num_physical_cores: OnceCell::new(),
        }
    }

    /// `KernelSupportsCoreScheduling`.
    fn kernel_supports_core_scheduling(&self) -> bool {
        *self.kernel_support.get_or_init(|| {
            // Test for kernel 4.19, 5.4 downstream support. Pass a bad
            // parameter: if it is supported, the result is ERANGE rather than
            // EINVAL.
            if let Err(errno) = self.system.prctl(PR_SET_CORE_SCHED, [2, 0, 0, 0]) {
                if errno == ERANGE {
                    return true;
                }
            }
            // Test for kernel 5.10 upstream support. Pass a bad pid. If it is
            // supported, the result is ENODEV (supported but not enabled) or
            // ESRCH (bad parameter).
            match self.system.prctl(
                PR_SCHED_CORE,
                [PR_SCHED_CORE_CREATE, PID_T_MAX, PIDTYPE_PID, 0],
            ) {
                Err(ENODEV) => false,
                Err(ESRCH) => true,
                _ => false,
            }
        })
    }

    /// `EnableCoreSchedulingIfAvailable`.
    pub fn enable_core_scheduling_if_available(&self) {
        if !self.kernel_supports_core_scheduling() || !self.features.is_enabled(&CORE_SCHEDULING) {
            return;
        }
        // prctl returns EINVAL for unknown functions. That is tolerated, and
        // the second call is made only if the first one fails.
        if self.system.prctl(PR_SET_CORE_SCHED, [1, 0, 0, 0]).is_err() {
            // A failure here is only logged (for errno other than EINVAL) in
            // the C++; the result is not used.
            let _ = self
                .system
                .prctl(PR_SCHED_CORE, [PR_SCHED_CORE_CREATE, 0, PIDTYPE_PID, 0]);
        }
    }

    /// `IsCoreSchedulingAvailable`.
    pub fn is_core_scheduling_available(&self) -> bool {
        if !self.kernel_supports_core_scheduling() {
            return false;
        }
        *self.has_vulns.get_or_init(|| {
            let sysfs_vulns = "/sys/devices/system/cpu/vulnerabilities";
            for name in ["l1tf", "mds"] {
                let vuln = format!("{sysfs_vulns}/{name}");
                if !self.system.path_exists(&vuln) {
                    continue;
                }
                let Some(contents) = self.system.read_file(&vuln) else {
                    continue;
                };
                // base::TrimWhitespaceASCII with TRIM_ALL: both ends only.
                let trimmed = trim_bytes(&contents);
                if trimmed != b"Not affected" {
                    return true;
                }
            }
            false
        })
    }

    /// `NumberOfPhysicalCores`: the number of distinct
    /// `thread_siblings_list` contents over all processors, at least 1.
    pub fn number_of_physical_cores(&self) -> usize {
        *self.num_physical_cores.get_or_init(|| {
            let mut lists: BTreeSet<Vec<u8>> = BTreeSet::new();
            for i in 0..self.system.number_of_processors() {
                let list = format!("/sys/devices/system/cpu/cpu{i}/topology/thread_siblings_list");
                // A file that cannot be read is skipped. The contents are
                // not trimmed, as in the C++.
                if let Some(contents) = self.system.read_file(&list) {
                    lists.insert(contents);
                }
            }
            lists.len().max(1)
        })
    }
}

/// `base::TRIM_ALL` on a `std::string`: the six ASCII whitespace bytes at
/// both ends.
fn trim_bytes(bytes: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let start = bytes
        .iter()
        .position(|b| !is_space(b))
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |last| last + 1);
    bytes.get(start..end).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    /// A fake kernel: `prctl` answers from a script, files come from a map.
    struct FakeSystem {
        /// Result of the first probe (`PR_SET_CORE_SCHED`, arg 2).
        legacy_probe: Result<(), i32>,
        /// Result of the `PR_SCHED_CORE` probe with `PID_T_MAX`.
        upstream_probe: Result<(), i32>,
        /// Result of the `PR_SET_CORE_SCHED, 1` enable call.
        enable_legacy: Result<(), i32>,
        /// Result of the `PR_SCHED_CORE` create call.
        enable_upstream: Result<(), i32>,
        files: BTreeMap<String, Vec<u8>>,
        processors: usize,
        prctl_calls: RefCell<Vec<(i32, [u64; 4])>>,
        reads: Cell<usize>,
    }

    impl Default for FakeSystem {
        fn default() -> Self {
            Self {
                legacy_probe: Ok(()),
                upstream_probe: Ok(()),
                enable_legacy: Ok(()),
                enable_upstream: Ok(()),
                files: BTreeMap::new(),
                processors: 0,
                prctl_calls: RefCell::new(Vec::new()),
                reads: Cell::new(0),
            }
        }
    }

    impl CoreSchedulingSystem for FakeSystem {
        fn prctl(&self, option: i32, args: [u64; 4]) -> Result<(), i32> {
            self.prctl_calls.borrow_mut().push((option, args));
            match (option, args) {
                (PR_SET_CORE_SCHED, [2, ..]) => self.legacy_probe,
                (PR_SCHED_CORE, [PR_SCHED_CORE_CREATE, PID_T_MAX, ..]) => self.upstream_probe,
                (PR_SET_CORE_SCHED, [1, ..]) => self.enable_legacy,
                (PR_SCHED_CORE, [PR_SCHED_CORE_CREATE, 0, ..]) => self.enable_upstream,
                _ => Err(22),
            }
        }
        fn path_exists(&self, path: &str) -> bool {
            self.files.contains_key(path)
        }
        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.reads.set(self.reads.get() + 1);
            self.files.get(path).cloned()
        }
        fn number_of_processors(&self) -> usize {
            self.processors
        }
    }

    fn features(enabled: bool) -> FeatureList {
        let mut list = FeatureList::default();
        list.set_enabled(&CORE_SCHEDULING, enabled);
        list
    }

    #[test]
    fn legacy_kernel_probe_enables_support() {
        let fake = FakeSystem {
            legacy_probe: Err(ERANGE),
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(true));
        cs.enable_core_scheduling_if_available();
        let calls = cs.system.prctl_calls.borrow().clone();
        // The legacy probe succeeds in reporting support, then the legacy
        // enable call is made, and it succeeds, so no second call is made.
        assert_eq!(
            calls,
            vec![
                (PR_SET_CORE_SCHED, [2, 0, 0, 0]),
                (PR_SET_CORE_SCHED, [1, 0, 0, 0])
            ]
        );
    }

    #[test]
    fn no_kernel_support_does_nothing() {
        let fake = FakeSystem {
            legacy_probe: Err(22),
            upstream_probe: Err(ENODEV),
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(true));
        cs.enable_core_scheduling_if_available();
        assert!(!cs.is_core_scheduling_available());
        // Only the two probes were made.
        assert_eq!(cs.system.prctl_calls.borrow().len(), 2);
    }

    #[test]
    fn disabled_feature_skips_enabling() {
        let fake = FakeSystem {
            legacy_probe: Err(ERANGE),
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(false));
        cs.enable_core_scheduling_if_available();
        assert_eq!(cs.system.prctl_calls.borrow().len(), 1);
    }

    #[test]
    fn upstream_probe_with_esrch_is_supported_and_enable_falls_back() {
        let fake = FakeSystem {
            legacy_probe: Err(22),
            upstream_probe: Err(ESRCH),
            enable_legacy: Err(22),
            enable_upstream: Ok(()),
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(true));
        cs.enable_core_scheduling_if_available();
        let calls = cs.system.prctl_calls.borrow().clone();
        assert_eq!(calls.len(), 4);
        assert_eq!(
            calls.last(),
            Some(&(PR_SCHED_CORE, [PR_SCHED_CORE_CREATE, 0, 0, 0]))
        );
    }

    #[test]
    fn vulnerability_files_decide_availability() {
        let mut files = BTreeMap::new();
        files.insert(
            "/sys/devices/system/cpu/vulnerabilities/l1tf".to_string(),
            b"Not affected\n".to_vec(),
        );
        files.insert(
            "/sys/devices/system/cpu/vulnerabilities/mds".to_string(),
            b"  Vulnerable: Clear CPU buffers\n".to_vec(),
        );
        let fake = FakeSystem {
            legacy_probe: Err(ERANGE),
            files,
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(true));
        assert!(cs.is_core_scheduling_available());
    }

    #[test]
    fn all_not_affected_means_not_required() {
        let mut files = BTreeMap::new();
        files.insert(
            "/sys/devices/system/cpu/vulnerabilities/l1tf".to_string(),
            b"Not affected".to_vec(),
        );
        let fake = FakeSystem {
            legacy_probe: Err(ERANGE),
            files,
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(true));
        assert!(!cs.is_core_scheduling_available());
    }

    #[test]
    fn physical_cores_counts_distinct_lists_and_is_at_least_one() {
        let mut files = BTreeMap::new();
        for i in 0..4 {
            files.insert(
                format!("/sys/devices/system/cpu/cpu{i}/topology/thread_siblings_list"),
                if i % 2 == 0 {
                    b"0,2\n".to_vec()
                } else {
                    b"1,3\n".to_vec()
                },
            );
        }
        let fake = FakeSystem {
            files,
            processors: 4,
            ..Default::default()
        };
        let cs = CoreScheduling::new(fake, features(true));
        assert_eq!(cs.number_of_physical_cores(), 2);

        let none = CoreScheduling::new(FakeSystem::default(), features(true));
        assert_eq!(none.number_of_physical_cores(), 1);
    }
}
