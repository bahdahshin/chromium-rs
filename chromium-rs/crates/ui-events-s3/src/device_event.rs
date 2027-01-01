// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/device/device_event.h` and `.cc`: a change of an input or
//! display device, as the device manager reports it.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// `ui::PropertyMap`. The C++ `base::flat_map` is a sorted map with unique
/// keys, which a `BTreeMap` is.
pub type PropertyMap = BTreeMap<String, String>;

/// `DeviceEvent::DeviceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    Input,
    Display,
}

/// `DeviceEvent::ActionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionType {
    Add,
    Remove,
    Change,
}

/// `ui::DeviceEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceEvent {
    device_type: DeviceType,
    action_type: ActionType,
    path: PathBuf,
    properties: PropertyMap,
}

impl DeviceEvent {
    /// `DeviceEvent(DeviceType, ActionType, const base::FilePath&,
    /// const PropertyMap& = PropertyMap())`. Pass an empty map for the default.
    pub fn new(
        device_type: DeviceType,
        action: ActionType,
        path: PathBuf,
        property_map: PropertyMap,
    ) -> Self {
        Self {
            device_type,
            action_type: action,
            path,
            properties: property_map,
        }
    }

    /// `device_type()`.
    pub fn device_type(&self) -> DeviceType {
        self.device_type
    }

    /// `action_type()`.
    pub fn action_type(&self) -> ActionType {
        self.action_type
    }

    /// `path()`: a copy of the path, as the C++ returns by value.
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    /// `properties()`: a copy of the properties, as the C++ returns by value.
    pub fn properties(&self) -> PropertyMap {
        self.properties.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors_return_what_was_given() {
        let mut properties = PropertyMap::new();
        properties.insert("NAME".to_owned(), "mouse".to_owned());
        let event = DeviceEvent::new(
            DeviceType::Input,
            ActionType::Add,
            PathBuf::from("/dev/input/event1"),
            properties.clone(),
        );
        assert_eq!(event.device_type(), DeviceType::Input);
        assert_eq!(event.action_type(), ActionType::Add);
        assert_eq!(event.path(), PathBuf::from("/dev/input/event1"));
        assert_eq!(event.properties(), properties);
    }
}
