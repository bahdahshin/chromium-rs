// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::TracingAgentObserverManager`: tells observers when a background
//! tracing agent is added or removed.
//!
//! The C++ class keeps one process-wide instance. Here it is kept per thread,
//! because nothing in this crate is shared between threads.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::services::tracing::public::mojom::background_tracing_agent::BackgroundTracingAgent;

/// `TracingAgentObserverManager::AgentObserver`.
pub trait AgentObserver {
    /// `OnAgentAdded`.
    fn on_agent_added(&self, agent: &dyn BackgroundTracingAgent);
    /// `OnAgentRemoved`.
    fn on_agent_removed(&self, agent: &dyn BackgroundTracingAgent);
}

/// `tracing::TracingAgentObserverManager`.
pub trait TracingAgentObserverManager {
    /// `AddAgentObserver`.
    fn add_agent_observer(&self, observer: Rc<dyn AgentObserver>);
    /// `RemoveAgentObserver`. The observer is compared by identity.
    fn remove_agent_observer(&self, observer: &Rc<dyn AgentObserver>);
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<dyn TracingAgentObserverManager>>> = const { RefCell::new(None) };
}

/// `TracingAgentObserverManager::SetInstance`. `None` removes the instance.
pub fn set_instance(instance: Option<Rc<dyn TracingAgentObserverManager>>) {
    INSTANCE.with(|slot| *slot.borrow_mut() = instance);
}

/// `TracingAgentObserverManager::GetInstance`. `None` if there is no instance.
pub fn get_instance() -> Option<Rc<dyn TracingAgentObserverManager>> {
    INSTANCE.with(|slot| slot.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoopManager;

    impl TracingAgentObserverManager for NoopManager {
        fn add_agent_observer(&self, _observer: Rc<dyn AgentObserver>) {}
        fn remove_agent_observer(&self, _observer: &Rc<dyn AgentObserver>) {}
    }

    #[test]
    fn instance_is_set_and_cleared() {
        assert!(get_instance().is_none());
        set_instance(Some(Rc::new(NoopManager)));
        assert!(get_instance().is_some());
        set_instance(None);
        assert!(get_instance().is_none());
    }
}
