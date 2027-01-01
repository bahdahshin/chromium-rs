// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/browsing_data/core/history_notice_utils.h` and `.cc`: whether the
//! Clear Browsing Data dialog and the history page should tell the user that
//! other forms of browsing history exist in their Google account.
//!
//! Differences from the C++:
//!
//! - The sync service and the web history service are traits, with the calls
//!   that these functions make. The C++ network traffic annotations are not
//!   needed here: they describe the request that the web history service makes.
//! - The callbacks are `Box<dyn FnOnce(bool)>`. The C++ `MergeBooleanCallbacks`
//!   is a shared `Rc<RefCell<..>>`, which frees itself when the last of its two
//!   callbacks has run (`DeleteSoon`). The target callback is taken out of the
//!   cell before it runs, so no borrow is held while it runs.

use std::cell::RefCell;
use std::rc::Rc;

use components_sync_base_2::data_type::DataType;
use components_variations_s2::channel::Channel;

/// The part of `syncer::SyncService` that these functions use.
pub trait SyncService {
    /// `GetActiveDataTypes().Has(data_type)`.
    fn active_data_types_has(&self, data_type: DataType) -> bool;
    /// `GetUserSettings()->IsUsingExplicitPassphrase()`.
    fn is_using_explicit_passphrase(&self) -> bool;
}

/// The part of `history::WebHistoryService` that these functions use.
pub trait WebHistoryService {
    /// `IsEnabled()`.
    fn is_enabled(&self) -> bool;
    /// `QueryWebAndAppActivity(callback, annotation)`: the callback gets the
    /// result of the request, which is false for an error.
    fn query_web_and_app_activity(&self, callback: Box<dyn FnOnce(bool)>);
    /// `QueryOtherFormsOfBrowsingHistory(channel, callback, annotation)`.
    fn query_other_forms_of_browsing_history(
        &self,
        channel: Channel,
        callback: Box<dyn FnOnce(bool)>,
    );
}

/// `MergeBooleanCallbacks`: runs `target` with the boolean product of the
/// results once `expected_call_count` of them have come in.
struct MergeBooleanCallbacks {
    expected_call_count: usize,
    target_callback: Option<Box<dyn FnOnce(bool)>>,
    final_response: bool,
    call_count: usize,
}

impl MergeBooleanCallbacks {
    /// `MergeBooleanCallbacks(expected_call_count, target_callback)`.
    fn new(
        expected_call_count: usize,
        target_callback: Box<dyn FnOnce(bool)>,
    ) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            expected_call_count,
            target_callback: Some(target_callback),
            final_response: true,
            call_count: 0,
        }))
    }

    /// `RunCallback(response)`.
    fn run_callback(merger: &Rc<RefCell<Self>>, response: bool) {
        let (target, final_response) = {
            let mut this = merger.borrow_mut();
            this.final_response &= response;
            this.call_count += 1;
            if this.call_count < this.expected_call_count {
                return;
            }
            (this.target_callback.take(), this.final_response)
        };
        // The borrow is released before the callback runs.
        if let Some(target) = target {
            target(final_response);
        }
    }
}

/// `ShouldShowNoticeAboutOtherFormsOfBrowsingHistory`.
pub fn should_show_notice_about_other_forms_of_browsing_history(
    sync_service: Option<&dyn SyncService>,
    history_service: Option<&dyn WebHistoryService>,
    callback: Box<dyn FnOnce(bool)>,
) {
    let (Some(sync_service), Some(history_service)) = (sync_service, history_service) else {
        callback(false);
        return;
    };
    if !sync_service.active_data_types_has(DataType::HistoryDeleteDirectives)
        || sync_service.is_using_explicit_passphrase()
        || !history_service.is_enabled()
    {
        callback(false);
        return;
    }
    history_service.query_web_and_app_activity(callback);
}

/// `ShouldPopupDialogAboutOtherFormsOfBrowsingHistory`: the result is true when
/// both queries return true.
pub fn should_popup_dialog_about_other_forms_of_browsing_history(
    sync_service: Option<&dyn SyncService>,
    history_service: Option<&dyn WebHistoryService>,
    channel: Channel,
    callback: Box<dyn FnOnce(bool)>,
) {
    let (Some(sync_service), Some(history_service)) = (sync_service, history_service) else {
        callback(false);
        return;
    };
    if !sync_service.active_data_types_has(DataType::HistoryDeleteDirectives)
        || sync_service.is_using_explicit_passphrase()
    {
        callback(false);
        return;
    }

    // The boolean product of QueryWebAndAppActivity and
    // QueryOtherFormsOfBrowsingHistory.
    let merger = MergeBooleanCallbacks::new(2, callback);
    let first = Rc::clone(&merger);
    history_service.query_web_and_app_activity(Box::new(move |response| {
        MergeBooleanCallbacks::run_callback(&first, response);
    }));
    let second = Rc::clone(&merger);
    history_service.query_other_forms_of_browsing_history(
        channel,
        Box::new(move |response| {
            MergeBooleanCallbacks::run_callback(&second, response);
        }),
    );
}

#[cfg(test)]
mod tests;
