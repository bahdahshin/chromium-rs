// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/installer/setup/configure_app_container_sandbox.h` and `.cc`.
//!
//! The SIDs are parsed from their SDDL strings, and the access is granted to
//! the paths, by calls that the caller supplies through [`AppContainerApi`].

/// `FILE_GENERIC_READ`.
pub const FILE_GENERIC_READ: u32 = 0x0012_0089;
/// `FILE_GENERIC_EXECUTE`.
pub const FILE_GENERIC_EXECUTE: u32 = 0x0012_00A0;
/// `OBJECT_INHERIT_ACE`.
pub const OBJECT_INHERIT_ACE: u32 = 0x1;
/// `CONTAINER_INHERIT_ACE`.
pub const CONTAINER_INHERIT_ACE: u32 = 0x2;

/// The SDDL string of the Chrome install files capability.
const CHROME_INSTALL_FILES_CAPABILITY_SID: &str =
    "S-1-15-3-1024-3424233489-972189580-2057154623-747635277-1604371224-316187997-3786583170-1043257646";
/// The SDDL string of the LPAC Chrome install files capability.
const LPAC_CHROME_INSTALL_FILES_CAPABILITY_SID: &str =
    "S-1-15-3-1024-2302894289-466761758-1166120688-1039016420-2430351297-4240214049-4028510897-3317428798";

/// The Windows calls for the app container: the SIDs and the access grants.
pub trait AppContainerApi {
    /// `base::win::Sid`.
    type Sid;

    /// `base::win::Sid::FromSddlStringVector(strings)`. `None` when one of the
    /// strings is not a SID.
    fn sids_from_sddl_string_vector(&self, strings: &[&str]) -> Option<Vec<Self::Sid>>;

    /// `base::win::GrantAccessToPath(path, sids, access_mask, inheritance)`.
    fn grant_access_to_path(
        &self,
        path: &str,
        sids: &[Self::Sid],
        access_mask: u32,
        inheritance: u32,
    ) -> bool;
}

/// `installer::GetInstallFilesCapabilitySids()`.
pub fn get_install_files_capability_sids<A: AppContainerApi>(api: &A) -> Option<Vec<A::Sid>> {
    api.sids_from_sddl_string_vector(&[
        CHROME_INSTALL_FILES_CAPABILITY_SID,
        LPAC_CHROME_INSTALL_FILES_CAPABILITY_SID,
    ])
}

/// `installer::ConfigureAppContainerSandbox(paths)`: grants the install files
/// capabilities read and execute access to each path. Every path is tried,
/// even after a failure. Returns whether all of them succeeded, and `true`
/// for an empty list.
pub fn configure_app_container_sandbox<A: AppContainerApi>(api: &A, paths: &[&str]) -> bool {
    let Some(sids) = get_install_files_capability_sids(api) else {
        return false;
    };

    let mut success = true;
    for path in paths {
        success = api.grant_access_to_path(
            path,
            &sids,
            FILE_GENERIC_READ | FILE_GENERIC_EXECUTE,
            CONTAINER_INHERIT_ACE | OBJECT_INHERIT_ACE,
        ) && success;
    }
    success
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// (path, sids, access mask, inheritance) for one grant.
    type Grant = (String, Vec<String>, u32, u32);

    /// Records the grants. The SIDs are their SDDL strings.
    #[derive(Default)]
    struct FakeAppContainer {
        /// (path, sids, access mask, inheritance) for each grant.
        grants: RefCell<Vec<Grant>>,
        /// The paths that fail to be granted.
        failing_paths: Vec<String>,
    }

    impl AppContainerApi for FakeAppContainer {
        type Sid = String;

        fn sids_from_sddl_string_vector(&self, strings: &[&str]) -> Option<Vec<String>> {
            Some(strings.iter().map(|s| s.to_string()).collect())
        }

        fn grant_access_to_path(
            &self,
            path: &str,
            sids: &[String],
            access_mask: u32,
            inheritance: u32,
        ) -> bool {
            self.grants.borrow_mut().push((
                path.to_string(),
                sids.to_vec(),
                access_mask,
                inheritance,
            ));
            !self.failing_paths.iter().any(|failing| failing == path)
        }
    }

    /// The configured DACL in the C++ test: two ACEs with access
    /// `0x1200a9` and flags `OICI`, one for each capability SID.
    const CONFIGURED_SIDS: [&str; 2] = [
        "S-1-15-3-1024-3424233489-972189580-2057154623-747635277-1604371224-316187997-3786583170-1043257646",
        "S-1-15-3-1024-2302894289-466761758-1166120688-1039016420-2430351297-4240214049-4028510897-3317428798",
    ];

    #[test]
    fn configure_app_container_sandbox() {
        let api = FakeAppContainer::default();
        assert!(super::configure_app_container_sandbox(
            &api,
            &["C:/testdir"]
        ));

        let grants = api.grants.borrow();
        assert_eq!(grants.len(), 1);
        let (path, sids, mask, inheritance) = &grants[0];
        assert_eq!(path, "C:/testdir");
        assert_eq!(sids, &CONFIGURED_SIDS);
        // The ACE access in the configured DACL is 0x1200a9, and its flags
        // are OICI.
        assert_eq!(*mask, 0x0012_00A9);
        assert_eq!(*inheritance, OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE);
    }

    #[test]
    fn configure_app_container_sandbox_for_multiple_dirs() {
        let api = FakeAppContainer::default();
        assert!(super::configure_app_container_sandbox(
            &api,
            &["C:/dirA", "C:/dirB"]
        ));

        let grants = api.grants.borrow();
        let paths: Vec<&str> = grants.iter().map(|grant| grant.0.as_str()).collect();
        assert_eq!(paths, ["C:/dirA", "C:/dirB"]);
        for (_, sids, _, _) in grants.iter() {
            assert_eq!(sids, &CONFIGURED_SIDS);
        }
    }

    #[test]
    fn report_success_on_empty_list() {
        let api = FakeAppContainer::default();
        assert!(super::configure_app_container_sandbox(&api, &[]));
        assert!(api.grants.borrow().is_empty());
    }

    #[test]
    fn every_path_is_tried_after_a_failure() {
        let api = FakeAppContainer {
            failing_paths: vec!["C:/dirA".to_string()],
            ..FakeAppContainer::default()
        };
        assert!(!super::configure_app_container_sandbox(
            &api,
            &["C:/dirA", "C:/dirB"]
        ));
        assert_eq!(api.grants.borrow().len(), 2);
    }
}
