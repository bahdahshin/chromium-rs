// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/glic_tab_restore_data.{h,cc}`.
//!
//! [`GlicTabRestoreData`] is the data of one `WebContents`, stored in that
//! contents until it is inserted into a tab strip. It uses the
//! `WebContentsUserData` helpers of `content-public-s3`.
//!
//! `GlicRestoredState` is move-only in C++. The Rust struct is not `Clone`
//! either.

use std::rc::Rc;

use content_public_s3::web_contents_user_data::{
    create_for_web_contents, from_web_contents, WebContentsUserDataBase, WebContentsUserDataHost,
};

/// `GlicRestoredState::InstanceInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceInfo {
    /// `instance_id`.
    pub instance_id: String,
    /// `conversation_id`.
    pub conversation_id: String,
}

/// `glic::GlicRestoredState`: the Glic state that a tab keeps while it is
/// restored.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct GlicRestoredState {
    /// `bound_instance`.
    pub bound_instance: InstanceInfo,
    /// `side_panel_open`.
    pub side_panel_open: bool,
    /// `pinned_instances`.
    pub pinned_instances: Vec<InstanceInfo>,
}

/// `glic::GlicTabRestoreData`: the restored state, kept on a `WebContents`.
///
/// The data is stored in the contents, and keeps only a weak reference to them.
pub struct GlicTabRestoreData<W: ?Sized + 'static> {
    web_contents: WebContentsUserDataBase<W>,
    state: GlicRestoredState,
}

impl<W: WebContentsUserDataHost + ?Sized + 'static> GlicTabRestoreData<W> {
    /// `GlicTabRestoreData(contents, state)`.
    fn new(contents: &Rc<W>, state: GlicRestoredState) -> Self {
        Self {
            web_contents: WebContentsUserDataBase::new(contents),
            state,
        }
    }

    /// `WebContentsUserData<GlicTabRestoreData>::CreateForWebContents(contents,
    /// state)`: stores the data on `contents`, unless it already has some.
    pub fn create_for_web_contents(contents: &Rc<W>, state: GlicRestoredState) {
        create_for_web_contents::<Self, W>(contents, |contents| Self::new(contents, state));
    }

    /// `WebContentsUserData<GlicTabRestoreData>::FromWebContents(contents)`: the
    /// data stored on `contents`, if any.
    pub fn from_web_contents(contents: &W) -> Option<Rc<Self>> {
        from_web_contents::<Self, W>(contents)
    }
}

impl<W: ?Sized + 'static> GlicTabRestoreData<W> {
    /// `state()`: the restored state.
    pub fn state(&self) -> &GlicRestoredState {
        &self.state
    }

    /// `GetWebContents()`: the contents, if they still exist.
    pub fn web_contents(&self) -> Option<Rc<W>> {
        self.web_contents.get_web_contents()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_empty() {
        let state = GlicRestoredState::default();
        assert_eq!(state.bound_instance, InstanceInfo::default());
        assert!(!state.side_panel_open);
        assert!(state.pinned_instances.is_empty());
    }
}
