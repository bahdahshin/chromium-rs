// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/breadcrumbs/core/breadcrumb_manager_browser_agent.{h,cc}`.
//!
//! The C++ class is a base class. Here the state is [`BreadcrumbAgentState`],
//! the pure virtual `PlatformLogEvent` is a method of the trait
//! [`BreadcrumbManagerBrowserAgent`], and the `Log*` methods are default
//! methods of the trait.

use std::sync::atomic::{AtomicI32, Ordering};

/// The next id, `next_unique_id` in `BreadcrumbManagerBrowserAgent()`.
static NEXT_UNIQUE_ID: AtomicI32 = AtomicI32::new(1);

/// The fields of `BreadcrumbManagerBrowserAgent`.
#[derive(Debug)]
pub struct BreadcrumbAgentState {
    /// `is_logging_enabled_`: true at start.
    is_logging_enabled: bool,
    /// `unique_id_`: unique across this run of the application.
    unique_id: i32,
}

impl BreadcrumbAgentState {
    /// `BreadcrumbManagerBrowserAgent()`: takes the next unique id.
    pub fn new() -> Self {
        Self {
            is_logging_enabled: true,
            unique_id: NEXT_UNIQUE_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// `unique_id()`.
    pub fn unique_id(&self) -> i32 {
        self.unique_id
    }
}

impl Default for BreadcrumbAgentState {
    fn default() -> Self {
        Self::new()
    }
}

/// `breadcrumbs::BreadcrumbManagerBrowserAgent`.
pub trait BreadcrumbManagerBrowserAgent {
    /// The state of the agent.
    fn state(&self) -> &BreadcrumbAgentState;

    /// The state of the agent, for the setter.
    fn state_mut(&mut self) -> &mut BreadcrumbAgentState;

    /// `PlatformLogEvent`: logs `event` for the associated browser.
    fn platform_log_event(&self, event: &[u8]);

    /// `IsLoggingEnabled()`.
    fn is_logging_enabled(&self) -> bool {
        self.state().is_logging_enabled
    }

    /// `SetLoggingEnabled(bool)`.
    fn set_logging_enabled(&mut self, enabled: bool) {
        self.state_mut().is_logging_enabled = enabled;
    }

    /// `unique_id()`.
    fn unique_id(&self) -> i32 {
        self.state().unique_id()
    }

    /// `LogEvent(const std::string& event)`: logs `Browser<id> <event>` when
    /// logging is enabled.
    fn log_event(&self, event: &[u8]) {
        if !self.is_logging_enabled() {
            return;
        }
        let mut text = format!("Browser{} ", self.unique_id()).into_bytes();
        text.extend_from_slice(event);
        self.platform_log_event(&text);
    }

    /// `LogTabsInserted(int num_tabs)`.
    fn log_tabs_inserted(&self, num_tabs: i32) {
        self.log_event(format!("Inserted {num_tabs} tabs").as_bytes());
    }

    /// `LogTabInsertedAt(tab_id, index, is_tab_active)`.
    fn log_tab_inserted_at(&self, tab_id: i32, index: i32, is_tab_active: bool) {
        let activating = if is_tab_active { "active" } else { "inactive" };
        self.log_event(format!("Insert {activating} Tab{tab_id} at {index}").as_bytes());
    }

    /// `LogTabsClosed(int num_tabs)`.
    fn log_tabs_closed(&self, num_tabs: i32) {
        self.log_event(format!("Closed {num_tabs} tabs").as_bytes());
    }

    /// `LogTabClosedAt(tab_id, index)`.
    fn log_tab_closed_at(&self, tab_id: i32, index: i32) {
        self.log_event(format!("Close Tab{tab_id} at {index}").as_bytes());
    }

    /// `LogTabMoved(tab_id, from_index, to_index)`.
    fn log_tab_moved(&self, tab_id: i32, from_index: i32, to_index: i32) {
        self.log_event(format!("Moved Tab{tab_id} from {from_index} to {to_index}").as_bytes());
    }

    /// `LogTabReplaced(old_tab_id, new_tab_id, index)`.
    fn log_tab_replaced(&self, old_tab_id: i32, new_tab_id: i32, index: i32) {
        self.log_event(
            format!("Replaced Tab{old_tab_id} with Tab{new_tab_id} at {index}").as_bytes(),
        );
    }

    /// `LogActiveTabChanged(old_tab_id, new_tab_id, index)`. The words are joined
    /// with a space. When `new_tab_id` is set, `index` is expected to be set. Without
    /// it, the `at` part is left out.
    fn log_active_tab_changed(
        &self,
        old_tab_id: Option<i32>,
        new_tab_id: Option<i32>,
        index: Option<usize>,
    ) {
        let mut words = vec!["Switch".to_owned()];
        if let Some(old) = old_tab_id {
            words.push(format!("from Tab{old}"));
        }
        if let Some(new) = new_tab_id {
            debug_assert!(index.is_some());
            match index {
                Some(index) => words.push(format!("to Tab{new} at {index}")),
                None => words.push(format!("to Tab{new}")),
            }
        }
        self.log_event(words.join(" ").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Agent {
        state: BreadcrumbAgentState,
        events: RefCell<Vec<Vec<u8>>>,
    }

    impl Agent {
        fn new() -> Self {
            Self {
                state: BreadcrumbAgentState::new(),
                events: RefCell::new(Vec::new()),
            }
        }
    }

    impl BreadcrumbManagerBrowserAgent for Agent {
        fn state(&self) -> &BreadcrumbAgentState {
            &self.state
        }
        fn state_mut(&mut self) -> &mut BreadcrumbAgentState {
            &mut self.state
        }
        fn platform_log_event(&self, event: &[u8]) {
            self.events.borrow_mut().push(event.to_vec());
        }
    }

    fn last(agent: &Agent) -> String {
        String::from_utf8(agent.events.borrow().last().cloned().unwrap_or_default())
            .unwrap_or_default()
    }

    #[test]
    fn unique_ids_increase() {
        let first = Agent::new();
        let second = Agent::new();
        assert!(second.unique_id() > first.unique_id());
        assert!(first.unique_id() >= 1);
    }

    #[test]
    fn logging_is_enabled_by_default_and_can_be_disabled() {
        let mut agent = Agent::new();
        assert!(agent.is_logging_enabled());
        agent.log_tabs_closed(2);
        agent.set_logging_enabled(false);
        assert!(!agent.is_logging_enabled());
        agent.log_tabs_closed(3);
        assert_eq!(1, agent.events.borrow().len());
        assert_eq!(
            format!("Browser{} Closed 2 tabs", agent.unique_id()),
            last(&agent)
        );
    }

    #[test]
    fn messages_match_cpp_format() {
        let agent = Agent::new();
        let id = agent.unique_id();
        agent.log_tabs_inserted(3);
        assert_eq!(format!("Browser{id} Inserted 3 tabs"), last(&agent));
        agent.log_tab_inserted_at(7, 1, true);
        assert_eq!(format!("Browser{id} Insert active Tab7 at 1"), last(&agent));
        agent.log_tab_inserted_at(8, 0, false);
        assert_eq!(
            format!("Browser{id} Insert inactive Tab8 at 0"),
            last(&agent)
        );
        agent.log_tab_closed_at(9, 2);
        assert_eq!(format!("Browser{id} Close Tab9 at 2"), last(&agent));
        agent.log_tab_moved(4, 1, 5);
        assert_eq!(format!("Browser{id} Moved Tab4 from 1 to 5"), last(&agent));
        agent.log_tab_replaced(1, 2, 3);
        assert_eq!(
            format!("Browser{id} Replaced Tab1 with Tab2 at 3"),
            last(&agent)
        );
    }

    #[test]
    fn active_tab_changed_joins_the_words() {
        let agent = Agent::new();
        let id = agent.unique_id();
        agent.log_active_tab_changed(Some(1), Some(2), Some(4));
        assert_eq!(
            format!("Browser{id} Switch from Tab1 to Tab2 at 4"),
            last(&agent)
        );
        agent.log_active_tab_changed(None, Some(5), Some(0));
        assert_eq!(format!("Browser{id} Switch to Tab5 at 0"), last(&agent));
        agent.log_active_tab_changed(Some(6), None, None);
        assert_eq!(format!("Browser{id} Switch from Tab6"), last(&agent));
    }

    #[test]
    fn log_event_passes_bytes_through() {
        let agent = Agent::new();
        agent.log_event(&[0xff, b'x']);
        let events = agent.events.borrow();
        assert!(events[0].ends_with(&[0xff, b'x']));
    }
}
