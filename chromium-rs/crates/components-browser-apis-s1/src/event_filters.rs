// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/tab_strip/utilities/event_filters.h` and
//! `event_filters.cc`.
//!
//! The C++ filters a `std::vector<tabs_api::mojom::TabsEventPtr>`. The
//! generated union `tabs_api::mojom::TabsEvent` is in no crate, so [`TabsEvent`]
//! stands in for it: one accessor per branch of the union, each giving the
//! payload of that branch when the event is of that kind.

/// The union `tabs_api::mojom::TabsEvent`, with one accessor per branch.
///
/// Each accessor is the C++ `is_<branch>()` test followed by `get_<branch>()`.
pub trait TabsEvent {
    /// The payload of `tabs_created_event`: `OnTabsCreatedEvent`.
    type TabsCreated;
    /// The payload of `nodes_closed_event`: `OnNodesClosedEvent`.
    type NodesClosed;
    /// The payload of `node_moved_event`: `OnNodeMovedEvent`.
    type NodeMoved;
    /// The payload of `data_changed_event`: `OnDataChangedEvent`.
    type DataChanged;
    /// The payload of `collection_created_event`: `OnCollectionCreatedEvent`.
    type CollectionCreated;

    /// `event->is_tabs_created_event()` and `get_tabs_created_event()`.
    fn tabs_created_event(&self) -> Option<&Self::TabsCreated>;
    /// `event->is_nodes_closed_event()` and `get_nodes_closed_event()`.
    fn nodes_closed_event(&self) -> Option<&Self::NodesClosed>;
    /// `event->is_node_moved_event()` and `get_node_moved_event()`.
    fn node_moved_event(&self) -> Option<&Self::NodeMoved>;
    /// `event->is_data_changed_event()` and `get_data_changed_event()`.
    fn data_changed_event(&self) -> Option<&Self::DataChanged>;
    /// `event->is_collection_created_event()` and
    /// `get_collection_created_event()`.
    fn collection_created_event(&self) -> Option<&Self::CollectionCreated>;
}

/// `FilterForTabsCreatedEvents`. Returns the payloads that are not owned by
/// the events, in their order.
pub fn filter_for_tabs_created_events<E: TabsEvent>(events: &[E]) -> Vec<&E::TabsCreated> {
    events.iter().filter_map(E::tabs_created_event).collect()
}

/// `FilterForNodesClosedEvents`.
pub fn filter_for_nodes_closed_events<E: TabsEvent>(events: &[E]) -> Vec<&E::NodesClosed> {
    events.iter().filter_map(E::nodes_closed_event).collect()
}

/// `FilterForNodeMovedEvents`.
pub fn filter_for_node_moved_events<E: TabsEvent>(events: &[E]) -> Vec<&E::NodeMoved> {
    events.iter().filter_map(E::node_moved_event).collect()
}

/// `FilterForDataChangedEvents`.
pub fn filter_for_data_changed_events<E: TabsEvent>(events: &[E]) -> Vec<&E::DataChanged> {
    events.iter().filter_map(E::data_changed_event).collect()
}

/// `FilterForCollectionCreatedEvents`.
pub fn filter_for_collection_created_events<E: TabsEvent>(
    events: &[E],
) -> Vec<&E::CollectionCreated> {
    events
        .iter()
        .filter_map(E::collection_created_event)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload of `OnTabsCreatedEvent`: the tabs that were created.
    #[derive(Debug, Default)]
    struct TabsCreated {
        tabs: Vec<u32>,
    }

    /// The payload of `OnNodesClosedEvent`: each node has an id.
    #[derive(Debug, Default)]
    struct NodesClosed {
        closed_nodes: Vec<String>,
    }

    /// The payload of `OnNodeMovedEvent`.
    #[derive(Debug, Default)]
    struct NodeMoved {
        id: String,
    }

    /// The payload of `OnDataChangedEvent`: a tab or a tab group, each with id.
    #[derive(Debug)]
    enum DataChanged {
        Tab { id: String },
        TabGroup { id: String },
    }

    /// The payload of `OnCollectionCreatedEvent`.
    #[derive(Debug, Default)]
    struct CollectionCreated;

    #[derive(Debug)]
    enum FakeEvent {
        TabsCreated(TabsCreated),
        NodesClosed(NodesClosed),
        NodeMoved(NodeMoved),
        DataChanged(DataChanged),
        CollectionCreated(CollectionCreated),
    }

    impl TabsEvent for FakeEvent {
        type TabsCreated = TabsCreated;
        type NodesClosed = NodesClosed;
        type NodeMoved = NodeMoved;
        type DataChanged = DataChanged;
        type CollectionCreated = CollectionCreated;

        fn tabs_created_event(&self) -> Option<&TabsCreated> {
            match self {
                FakeEvent::TabsCreated(event) => Some(event),
                _ => None,
            }
        }
        fn nodes_closed_event(&self) -> Option<&NodesClosed> {
            match self {
                FakeEvent::NodesClosed(event) => Some(event),
                _ => None,
            }
        }
        fn node_moved_event(&self) -> Option<&NodeMoved> {
            match self {
                FakeEvent::NodeMoved(event) => Some(event),
                _ => None,
            }
        }
        fn data_changed_event(&self) -> Option<&DataChanged> {
            match self {
                FakeEvent::DataChanged(event) => Some(event),
                _ => None,
            }
        }
        fn collection_created_event(&self) -> Option<&CollectionCreated> {
            match self {
                FakeEvent::CollectionCreated(event) => Some(event),
                _ => None,
            }
        }
    }

    #[test]
    fn filter_events() {
        let events = vec![
            FakeEvent::TabsCreated(TabsCreated { tabs: vec![1, 2] }),
            FakeEvent::NodesClosed(NodesClosed {
                closed_nodes: vec!["111".to_string()],
            }),
            FakeEvent::NodeMoved(NodeMoved {
                id: "222".to_string(),
            }),
            FakeEvent::DataChanged(DataChanged::Tab {
                id: "333".to_string(),
            }),
            FakeEvent::DataChanged(DataChanged::TabGroup {
                id: "444".to_string(),
            }),
            FakeEvent::CollectionCreated(CollectionCreated),
        ];

        let created_tabs = filter_for_tabs_created_events(&events);
        let closed_nodes = filter_for_nodes_closed_events(&events);
        let moved_tabs = filter_for_node_moved_events(&events);
        let created_groups = filter_for_collection_created_events(&events);
        let data_changed_events = filter_for_data_changed_events(&events);

        assert_eq!(created_tabs.len(), 1);
        assert_eq!(created_tabs[0].tabs.len(), 2);
        assert_eq!(closed_nodes.len(), 1);
        assert_eq!(closed_nodes[0].closed_nodes[0], "111");
        assert_eq!(moved_tabs.len(), 1);
        assert_eq!(moved_tabs[0].id, "222");
        assert_eq!(created_groups.len(), 1);
        assert_eq!(data_changed_events.len(), 2);
        match data_changed_events[0] {
            DataChanged::Tab { id } => assert_eq!(id, "333"),
            other => panic!("expected a tab, got {other:?}"),
        }
        match data_changed_events[1] {
            DataChanged::TabGroup { id } => assert_eq!(id, "444"),
            other => panic!("expected a tab group, got {other:?}"),
        }
    }

    #[test]
    fn no_events_gives_nothing() {
        let events: Vec<FakeEvent> = Vec::new();
        assert!(filter_for_tabs_created_events(&events).is_empty());
        assert!(filter_for_nodes_closed_events(&events).is_empty());
        assert!(filter_for_node_moved_events(&events).is_empty());
        assert!(filter_for_data_changed_events(&events).is_empty());
        assert!(filter_for_collection_created_events(&events).is_empty());
    }
}
