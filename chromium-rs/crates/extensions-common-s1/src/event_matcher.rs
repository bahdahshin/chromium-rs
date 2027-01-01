// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/event_matcher.{h,cc}`: decides whether an event
//! matches the filter that a listener registered.

use chromium_base::value::{Dict, Value};

use crate::mojom::EventFilteringInfo;

/// `kEventFilterServiceTypeKey`.
pub const EVENT_FILTER_SERVICE_TYPE_KEY: &str = "serviceType";

/// The key of the URL filters in the filter dictionary.
const URL_FILTERS_KEY: &str = "url";
/// The key of the window types in the filter dictionary.
const WINDOW_TYPES_KEY: &str = "windowTypes";
/// The key of the instance id in the filter dictionary (a literal in the C++).
const INSTANCE_ID_KEY: &str = "instanceId";

/// `EventMatcher`. Holds one event filter, for example `{url: [{hostSuffix:
/// 'google.com'}]}`. The valid keys of the filter depend on the event.
#[derive(Debug)]
pub struct EventMatcher {
    filter: Dict,
    routing_id: i32,
}

impl EventMatcher {
    /// `EventMatcher(base::DictValue filter, int routing_id)`.
    pub fn new(filter: Dict, routing_id: i32) -> Self {
        EventMatcher { filter, routing_id }
    }

    /// `EventMatcher::MatchNonURLCriteria()`: whether the event satisfies the
    /// criteria of the filter, not counting the URL criteria.
    pub fn match_non_url_criteria(&self, event_info: &EventFilteringInfo) -> bool {
        if let Some(instance_id) = event_info.instance_id {
            return instance_id == self.get_instance_id();
        }
        if let Some(window_type) = &event_info.window_type {
            let window_type_count = self.get_window_type_count();
            for i in 0..window_type_count {
                if let Some(candidate) = self.get_window_type(i) {
                    if candidate == window_type {
                        return true;
                    }
                }
            }
            return false;
        }
        if let Some(window_exposed_by_default) = event_info.window_exposed_by_default {
            // An event with a `window_exposed_by_default` is relevant to the
            // listener only if no window type filter is set.
            if self.get_window_type_count() > 0 {
                return false;
            }
            return window_exposed_by_default;
        }
        let service_type_filter = self.get_service_type_filter();
        service_type_filter.is_empty()
            || event_info.service_type.as_deref() == Some(service_type_filter)
    }

    /// `EventMatcher::GetURLFilterCount()`.
    pub fn get_url_filter_count(&self) -> i32 {
        match self.filter.get(URL_FILTERS_KEY).and_then(Value::as_list) {
            Some(url_filters) => url_filters.len() as i32,
            None => 0,
        }
    }

    /// `EventMatcher::GetURLFilter()`: the URL filter at index `i`, if it is a
    /// dictionary. An index that is negative or out of range gives `None`.
    pub fn get_url_filter(&self, i: i32) -> Option<&Dict> {
        let url_filters = self.filter.get(URL_FILTERS_KEY).and_then(Value::as_list)?;
        let index = usize::try_from(i).ok()?;
        url_filters.get(index).and_then(Value::as_dict)
    }

    /// `EventMatcher::HasURLFilters()`.
    pub fn has_url_filters(&self) -> bool {
        self.get_url_filter_count() != 0
    }

    /// `EventMatcher::value()`: the filter.
    pub fn value(&self) -> &Dict {
        &self.filter
    }

    /// `EventMatcher::routing_id()`.
    pub fn routing_id(&self) -> i32 {
        self.routing_id
    }

    /// `GetWindowTypeCount()`: the number of entries of the window types list.
    fn get_window_type_count(&self) -> i32 {
        match self.filter.get(WINDOW_TYPES_KEY).and_then(Value::as_list) {
            Some(window_types) => window_types.len() as i32,
            None => 0,
        }
    }

    /// `GetWindowType(i, out)`: the window type at index `i`, if the index is in
    /// range and the entry is a string.
    fn get_window_type(&self, i: i32) -> Option<&str> {
        let window_types = self.filter.get(WINDOW_TYPES_KEY).and_then(Value::as_list)?;
        let index = usize::try_from(i).ok()?;
        window_types.get(index).and_then(Value::as_str)
    }

    /// `GetServiceTypeFilter()`: the service type of the filter. It is empty if
    /// there is none, or if it is not ASCII.
    fn get_service_type_filter(&self) -> &str {
        match self
            .filter
            .get(EVENT_FILTER_SERVICE_TYPE_KEY)
            .and_then(Value::as_str)
        {
            Some(value) if value.is_ascii() => value,
            _ => "",
        }
    }

    /// `GetInstanceID()`: the instance id of the filter, or 0 if there is none.
    fn get_instance_id(&self) -> i32 {
        self.filter
            .get(INSTANCE_ID_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(json: &str) -> Dict {
        Value::from_json(json)
            .and_then(|value| value.as_dict().cloned())
            .expect("valid test JSON")
    }

    fn info() -> EventFilteringInfo {
        EventFilteringInfo::default()
    }

    #[test]
    fn instance_id_decides_when_present() {
        let matcher = EventMatcher::new(dict(r#"{"instanceId": 7}"#), 3);
        let mut event = info();
        event.instance_id = Some(7);
        assert!(matcher.match_non_url_criteria(&event));
        event.instance_id = Some(8);
        assert!(!matcher.match_non_url_criteria(&event));
        // Without an instance id in the filter, the default is 0.
        let unset = EventMatcher::new(dict("{}"), 3);
        event.instance_id = Some(0);
        assert!(unset.match_non_url_criteria(&event));
    }

    #[test]
    fn window_types_match_by_name() {
        let matcher = EventMatcher::new(dict(r#"{"windowTypes": ["popup", 5, "normal"]}"#), 1);
        let mut event = info();
        event.window_type = Some("normal".to_owned());
        assert!(matcher.match_non_url_criteria(&event));
        event.window_type = Some("devtools".to_owned());
        assert!(!matcher.match_non_url_criteria(&event));
        // A non-string entry is skipped, not matched.
        event.window_type = Some("5".to_owned());
        assert!(!matcher.match_non_url_criteria(&event));
    }

    #[test]
    fn window_exposed_by_default_needs_no_window_types() {
        let plain = EventMatcher::new(dict("{}"), 1);
        let typed = EventMatcher::new(dict(r#"{"windowTypes": ["popup"]}"#), 1);
        let mut event = info();
        event.window_exposed_by_default = Some(true);
        assert!(plain.match_non_url_criteria(&event));
        assert!(!typed.match_non_url_criteria(&event));
        event.window_exposed_by_default = Some(false);
        assert!(!plain.match_non_url_criteria(&event));
    }

    #[test]
    fn service_type_filter() {
        let matcher = EventMatcher::new(dict(r#"{"serviceType": "svc"}"#), 1);
        let mut event = info();
        assert!(!matcher.match_non_url_criteria(&event));
        event.service_type = Some("svc".to_owned());
        assert!(matcher.match_non_url_criteria(&event));
        event.service_type = Some("other".to_owned());
        assert!(!matcher.match_non_url_criteria(&event));
        // An empty filter matches any event.
        let empty = EventMatcher::new(dict(r#"{"serviceType": ""}"#), 1);
        assert!(empty.match_non_url_criteria(&event));
        // A service type that is not ASCII is no filter.
        let non_ascii = EventMatcher::new(dict(r#"{"serviceType": "svc\u00e9"}"#), 1);
        assert!(non_ascii.match_non_url_criteria(&event));
    }

    #[test]
    fn url_filters() {
        let matcher = EventMatcher::new(dict(r#"{"url": [{"hostSuffix": "google.com"}, 4]}"#), 9);
        assert_eq!(matcher.get_url_filter_count(), 2);
        assert!(matcher.has_url_filters());
        assert_eq!(
            matcher.get_url_filter(0).and_then(|f| f.get("hostSuffix")),
            Some(&Value::String("google.com".to_owned()))
        );
        // A non-dictionary entry is not a filter.
        assert!(matcher.get_url_filter(1).is_none());
        assert!(matcher.get_url_filter(2).is_none());
        assert!(matcher.get_url_filter(-1).is_none());
        assert_eq!(matcher.routing_id(), 9);
        assert_eq!(matcher.value().len(), 1);
        let none = EventMatcher::new(dict("{}"), 0);
        assert_eq!(none.get_url_filter_count(), 0);
        assert!(!none.has_url_filters());
    }
}
