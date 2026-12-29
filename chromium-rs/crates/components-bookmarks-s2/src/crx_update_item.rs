// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/crx_update_item.h`.
//!
//! The header has no functions. `CrxUpdateItem` is a plain data type, and the
//! types it uses come from `update_client.h`, which no crate has. Its
//! `ComponentState` enum and the `CrxInstaller::Result` struct are short, so
//! they are ported here. `CrxComponent` is the stand-in of
//! `components-zucchini-s2`, which has only the two fields the update code
//! uses, so [`CrxUpdateItem::component`] may lack fields that C++ has.

use std::collections::BTreeMap;

use chromium_base::time::TimeTicks;
use components_update_client_s1::update_client_errors::{CategorizedError, ErrorCategory};
use components_update_client_s1::version::Version;
use components_zucchini_s2::utils::CrxComponent;

/// `update_client::ComponentState` (from `update_client.h`). The pipeline
/// substates `Downloading`, `Decompressing`, `Patching` and `Run` are listed
/// here too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComponentState {
    /// The component has not yet been checked for updates.
    #[default]
    New,
    /// The component is being checked for updates now.
    Checking,
    /// An update is available and will soon be processed.
    CanUpdate,
    /// An update is being downloaded.
    Downloading,
    /// An update is being decompressed.
    Decompressing,
    /// A patch is being applied.
    Patching,
    /// An update is being installed.
    Updating,
    /// An update was successfully applied.
    Updated,
    /// The component was already up to date.
    UpToDate,
    /// The service encountered an error.
    UpdateError,
    /// The component is running a server-specified action.
    Run,
}

/// `CrxInstaller::Result` (from `update_client.h`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstallerResult {
    /// The install is successful if and only if `result.category` is `None`.
    /// `result.code` may be non-zero for a successful install.
    pub result: CategorizedError,
    /// Localized text displayed to the user, if applicable.
    pub installer_text: String,
    /// Shell command run at the end of the install, if applicable. This string
    /// must be escaped to be a command line.
    pub installer_cmd_line: String,
}

/// `update_client::CrxUpdateItem`.
#[derive(Clone, Debug)]
pub struct CrxUpdateItem {
    pub state: ComponentState,
    pub id: String,
    /// The value is provided by the caller, in response to the
    /// `CrxDataCallback`. Without it, for instance when the CRX was
    /// uninstalled, the component is not present.
    pub component: Option<CrxComponent>,
    /// The time of the last update check for this CRX.
    pub last_check: TimeTicks,
    pub next_version: Version,
    pub next_fp: String,
    /// The byte counts are valid for the URL being fetched. `total_bytes` is
    /// the size of the CRX file, and `downloaded_bytes` is how much has been
    /// downloaded so far. The downloader may move between URLs, so
    /// `downloaded_bytes` may go down. `-1` means that the count is unknown.
    pub downloaded_bytes: i64,
    pub total_bytes: i64,
    /// `-1` means that the progress is unknown.
    pub install_progress: i32,
    pub error_category: ErrorCategory,
    pub error_code: i32,
    pub extra_code1: i32,
    pub custom_updatecheck_data: BTreeMap<String, String>,
    /// Provided by the `UpdateClient` when the install completes.
    pub installer_result: Option<InstallerResult>,
    /// The top-level state before the latest transition, or `New` before the
    /// first one. The pipeline substates are grouped under `Updating`: a change
    /// between them does not update `previous_state`, and leaving the update
    /// pipeline reports `Updating`.
    pub previous_state: ComponentState,
}

impl Default for CrxUpdateItem {
    /// The C++ defaults: `kNew`, `-1` byte counts and progress, and no error.
    fn default() -> Self {
        Self {
            state: ComponentState::New,
            id: String::new(),
            component: None,
            last_check: TimeTicks::default(),
            next_version: Version::default(),
            next_fp: String::new(),
            downloaded_bytes: -1,
            total_bytes: -1,
            install_progress: -1,
            error_category: ErrorCategory::None,
            error_code: 0,
            extra_code1: 0,
            custom_updatecheck_data: BTreeMap::new(),
            installer_result: None,
            previous_state: ComponentState::New,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_header() {
        let item = CrxUpdateItem::default();
        assert_eq!(item.state, ComponentState::New);
        assert_eq!(item.downloaded_bytes, -1);
        assert_eq!(item.total_bytes, -1);
        assert_eq!(item.install_progress, -1);
        assert_eq!(item.error_code, 0);
        assert!(item.component.is_none());
        assert!(item.installer_result.is_none());
        assert_eq!(item.previous_state, ComponentState::New);
    }
}
