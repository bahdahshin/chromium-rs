// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_tracing_event_matcher.h` and
//! `.cc`.

use std::collections::BTreeMap;

use chrome_browser_s2::arc_tracing_event::ArcTracingEvent;
use chromium_base::strings::{string_to_int, trim_ascii_whitespace};

/// `arc::ArcTracingEventMatcher`: matches events by phase, category, name and
/// arguments.
///
/// The text has the form `category:name[*]?(arg_name=arg_value;..)`, such as
/// `exo:Surface::Attach(buffer_id=0x7f9f5110690)` or `android:HW_VSYNC_0|*`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArcTracingEventMatcher {
    // `0` means no phase is set, as in the C++ `char` default.
    phase: u8,
    category: String,
    name: String,
    // True when `name` is a prefix to match instead of the whole name.
    name_prefix_match: bool,
    args: BTreeMap<String, String>,
}

impl ArcTracingEventMatcher {
    /// `ArcTracingEventMatcher()`: matches every event.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ArcTracingEventMatcher(const std::string& data)`.
    ///
    /// # Panics
    ///
    /// Panics when `data` starts with `:` or when its category is empty, as
    /// the C++ `CHECK`s do.
    pub fn from_data(data: &str) -> Self {
        let mut matcher = Self::default();
        let (category, mut name) = match data.find(':') {
            Some(position) => {
                assert!(position != 0, "the category must not be empty");
                (&data[..position], &data[position + 1..])
            }
            // `npos + 1` wraps to 0 in C++, so the name is the whole text.
            None => (data, data),
        };
        assert!(!category.is_empty(), "the category must not be empty");
        matcher.category = category.to_owned();

        if let Some(position) = name.find('(') {
            // The C++ takes the argument list up to the last character, which
            // is `)`. A text that ends right after `(` has no arguments.
            let start = position + 1;
            let end = if name.len() >= position + 2 {
                name.len() - 1
            } else {
                start
            };
            let args = name.get(start..end).unwrap_or("");
            for arg in args
                .split(';')
                .map(trim_ascii_whitespace)
                .filter(|arg| !arg.is_empty())
            {
                // Without `=`, the key and the value are both the whole text.
                let (key, value) = match arg.find('=') {
                    Some(separator) => (&arg[..separator], &arg[separator + 1..]),
                    None => (arg, arg),
                };
                matcher.args.insert(key.to_owned(), value.to_owned());
            }
            name = &name[..position];
        }

        // A name that ends with `*` is a prefix to match.
        if let Some(stripped) = name.strip_suffix('*') {
            name = stripped;
            matcher.name_prefix_match = true;
        }
        matcher.name = name.to_owned();
        matcher
    }

    /// `ArcTracingEventMatcher::Match`: true when `event` matches all the
    /// criteria that are set.
    pub fn matches(&self, event: &ArcTracingEvent) -> bool {
        if self.phase != 0 && self.phase != event.get_phase() {
            return false;
        }
        if !self.category.is_empty() && event.get_category() != self.category {
            return false;
        }
        let event_name = event.get_name();
        if !self.name.is_empty() && !self.name_prefix_match && event_name != self.name {
            return false;
        }
        if self.name_prefix_match && !event_name.starts_with(&self.name) {
            return false;
        }
        self.args
            .iter()
            .all(|(key, value)| event.get_arg_as_string(key, "") == *value)
    }

    /// `ArcTracingEventMatcher::ReadAndroidEventInt64`: for a prefix matcher,
    /// reads the number that follows the prefix in the name of `event`.
    pub fn read_android_event_int64(&self, event: &ArcTracingEvent) -> Option<i64> {
        let event_name = event.get_name();
        if !self.name_prefix_match {
            return None;
        }
        let rest = event_name.strip_prefix(self.name.as_str())?;
        string_to_int::<i64>(rest)
    }

    /// `ArcTracingEventMatcher::SetPhase`: sets the expected phase. `0` clears it.
    pub fn set_phase(&mut self, phase: u8) -> &mut Self {
        self.phase = phase;
        self
    }

    /// `ArcTracingEventMatcher::SetCategory`.
    pub fn set_category(&mut self, category: &str) -> &mut Self {
        self.category = category.to_owned();
        self
    }

    /// `ArcTracingEventMatcher::SetName`.
    pub fn set_name(&mut self, name: &str) -> &mut Self {
        self.name = name.to_owned();
        self
    }

    /// `ArcTracingEventMatcher::AddArgument`: adds an expected argument.
    pub fn add_argument(&mut self, key: &str, value: &str) -> &mut Self {
        self.args.insert(key.to_owned(), value.to_owned());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;

    fn make_event(json: &str) -> ArcTracingEvent {
        let Some(Value::Dict(dict)) =
            Value::from_json_with(json, chromium_base::value::JsonOptions::CHROMIUM_EXTENSIONS)
        else {
            panic!("the event must be a dictionary");
        };
        ArcTracingEvent::new(dict)
    }

    #[test]
    fn category_name_match() {
        let matcher = ArcTracingEventMatcher::from_data("exo:Surface::Attach");

        assert!(matcher.matches(&make_event(r#"{"cat":"exo","name":"Surface::Attach"}"#)));
        assert!(!matcher.matches(&make_event(r#"{"cat":"exo","name":"Surface::Attac"}"#)));
        assert!(!matcher.matches(&make_event(r#"{"cat":"exo","name":"Surface::AttacH"}"#)));
        assert!(!matcher.matches(&make_event(r#"{"cat":"exo","name":"Surface::Attach2"}"#)));
        assert!(!matcher.matches(&make_event(r#"{"cat":"android","name":"Surface::Attach"}"#)));
    }

    #[test]
    fn category_name_prefix_match() {
        let matcher = ArcTracingEventMatcher::from_data("android:ARC_VSYNC|*");

        assert!(!matcher.matches(&make_event(r#"{"cat":"android","name":"ARC_VSYNC"}"#)));
        assert!(matcher.matches(&make_event(r#"{"cat":"android","name":"ARC_VSYNC|"}"#)));
        assert!(matcher.matches(&make_event(r#"{"cat":"android","name":"ARC_VSYNC|123"}"#)));
        assert!(matcher.matches(&make_event(r#"{"cat":"android","name":"ARC_VSYNC|abc"}"#)));
        assert!(!matcher.matches(&make_event(r#"{"cat":"android","name":"XARC_VSYNC|123"}"#)));
    }

    #[test]
    fn category_name_prefix_android_int64() {
        let matcher = ArcTracingEventMatcher::from_data("android:ARC_VSYNC|*");

        assert_eq!(
            None,
            matcher.read_android_event_int64(&make_event(r#"{"name":"ARC_VSYNC"}"#))
        );
        assert_eq!(
            None,
            matcher.read_android_event_int64(&make_event(r#"{"name":"ARC_VSYNC|"}"#))
        );
        assert_eq!(
            None,
            matcher.read_android_event_int64(&make_event(r#"{"name":"ARC_VSYNC|abc"}"#))
        );
        assert_eq!(
            Some(0),
            matcher.read_android_event_int64(&make_event(r#"{"name":"ARC_VSYNC|0"}"#))
        );
        assert_eq!(
            Some(777_777_777_777),
            matcher.read_android_event_int64(&make_event(r#"{"name":"ARC_VSYNC|777777777777"}"#))
        );
        assert_eq!(
            Some(-777_777_777_777),
            matcher.read_android_event_int64(&make_event(r#"{"name":"ARC_VSYNC|-777777777777"}"#))
        );
    }
}
