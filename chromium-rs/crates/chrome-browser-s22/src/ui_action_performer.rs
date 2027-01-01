// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/growth/ui_action_performer.{h,cc}`.
//!
//! The C++ class derives from `growth::ActionPerformer`, which has no overrides
//! here. Its subclasses implement `run` and `action_type`. In Rust this type is
//! the observer part: a subclass holds one and calls its `notify_...` methods.

use crate::growth_metrics::CampaignButtonId;
use chromium_base::observers::ObserverList;
use std::rc::Rc;

/// `UiActionPerformer::Observer`.
pub trait UiActionPerformerObserver {
    /// Called when the UI is about to be shown. The UI may or may not show.
    fn on_ready_to_log_impression(
        &self,
        campaign_id: i32,
        group_id: Option<i32>,
        should_log_cros_events: bool,
    );

    /// Called when the UI is dismissed. Any button press could dismiss the UI,
    /// and the UI could dismiss itself after some time.
    fn on_dismissed(
        &self,
        campaign_id: i32,
        group_id: Option<i32>,
        should_mark_dismissed: bool,
        should_log_cros_events: bool,
    );

    /// Called when a button of the UI (if there is one) is pressed.
    fn on_button_pressed(
        &self,
        campaign_id: i32,
        group_id: Option<i32>,
        button_id: CampaignButtonId,
        should_mark_dismissed: bool,
        should_log_cros_events: bool,
    );
}

/// Sends the UI events to the observers that were added.
#[derive(Default)]
pub struct UiActionPerformer {
    observers: ObserverList<dyn UiActionPerformerObserver>,
}

impl UiActionPerformer {
    /// `AddObserver(observer)`.
    pub fn add_observer(&self, observer: &Rc<dyn UiActionPerformerObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&self, observer: &Rc<dyn UiActionPerformerObserver>) {
        self.observers.remove(observer);
    }

    /// `NotifyReadyToLogImpression(...)`.
    pub fn notify_ready_to_log_impression(
        &self,
        campaign_id: i32,
        group_id: Option<i32>,
        should_log_cros_events: bool,
    ) {
        self.observers.notify(|observer| {
            observer.on_ready_to_log_impression(campaign_id, group_id, should_log_cros_events);
        });
    }

    /// `NotifyDismissed(...)`.
    pub fn notify_dismissed(
        &self,
        campaign_id: i32,
        group_id: Option<i32>,
        should_mark_dismissed: bool,
        should_log_cros_events: bool,
    ) {
        self.observers.notify(|observer| {
            observer.on_dismissed(
                campaign_id,
                group_id,
                should_mark_dismissed,
                should_log_cros_events,
            );
        });
    }

    /// `NotifyButtonPressed(...)`.
    pub fn notify_button_pressed(
        &self,
        campaign_id: i32,
        group_id: Option<i32>,
        button_id: CampaignButtonId,
        should_mark_dismissed: bool,
        should_log_cros_events: bool,
    ) {
        self.observers.notify(|observer| {
            observer.on_button_pressed(
                campaign_id,
                group_id,
                button_id,
                should_mark_dismissed,
                should_log_cros_events,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Recorder {
        calls: RefCell<Vec<String>>,
    }

    impl UiActionPerformerObserver for Recorder {
        fn on_ready_to_log_impression(&self, campaign_id: i32, group_id: Option<i32>, log: bool) {
            self.calls
                .borrow_mut()
                .push(format!("impression {campaign_id} {group_id:?} {log}"));
        }

        fn on_dismissed(&self, campaign_id: i32, group_id: Option<i32>, mark: bool, log: bool) {
            self.calls
                .borrow_mut()
                .push(format!("dismissed {campaign_id} {group_id:?} {mark} {log}"));
        }

        fn on_button_pressed(
            &self,
            campaign_id: i32,
            group_id: Option<i32>,
            button_id: CampaignButtonId,
            mark: bool,
            log: bool,
        ) {
            self.calls.borrow_mut().push(format!(
                "button {campaign_id} {group_id:?} {button_id:?} {mark} {log}"
            ));
        }
    }

    #[test]
    fn observers_receive_events_in_order() {
        let performer = UiActionPerformer::default();
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn UiActionPerformerObserver> = recorder.clone();
        performer.add_observer(&observer);

        performer.notify_ready_to_log_impression(7, None, true);
        performer.notify_dismissed(7, Some(2), true, false);
        performer.notify_button_pressed(7, Some(2), CampaignButtonId::Primary, false, true);

        assert_eq!(
            *recorder.calls.borrow(),
            vec![
                "impression 7 None true".to_owned(),
                "dismissed 7 Some(2) true false".to_owned(),
                "button 7 Some(2) Primary false true".to_owned(),
            ]
        );
    }

    #[test]
    fn removed_observers_receive_nothing() {
        let performer = UiActionPerformer::default();
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn UiActionPerformerObserver> = recorder.clone();
        performer.add_observer(&observer);
        performer.remove_observer(&observer);

        performer.notify_dismissed(1, None, false, false);
        assert!(recorder.calls.borrow().is_empty());
    }
}
