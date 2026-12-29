// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_display_config.{h,cc}`.
//!
//! The C++ class converts to and from GVariant, the GLib type that GNOME's
//! D-Bus API uses. The conversions use `GVariantRef` of
//! `remoting-host-s4`, which holds the value in Rust. The layout logic is
//! ported as well.
//!
//! Differences from the C++:
//! - The monitors are in a `BTreeMap`, which is ordered by name as the C++
//!   `std::map` is.
//! - `AddMonitorFromVariant` and `AddLogicalMonitorFromVariant` ignore a value
//!   of the wrong type, as the C++ does, but without a log message.
//! - `PackVertically` sorts with a stable sort. The C++ `std::ranges::sort` is
//!   not stable, so the order of monitors with the same y is not fixed there.
//! - Integer additions saturate. The C++ overflows, which is undefined.
//! - Logging is left out.

use std::collections::BTreeMap;

use chromium_base::strings::string_to_int;

use crate::persistent_hash::persistent_hash;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s1::webrtc_types::ScreenId;
use remoting_host_s3::linux::gvariant_type::Type;
use remoting_host_s4::linux::gvariant_ref::GVariantRef;
use ui_gfx_s2::geometry::rect::Rect;

/// The format of an entry of the `monitors` property of GetCurrentState().
const MONITOR_FORMAT: &str = "((ssss)a(siiddada{sv})a{sv})";
/// The format of an entry of the `logical_monitors` property.
const LOGICAL_MONITOR_FORMAT: &str = "(iiduba(ssss)a{sv})";

/// `g_variant_lookup()` with the format "b": the boolean stored under `key`
/// in the dictionary `properties`, where the values are variants. False if the
/// key is missing or its value is not a boolean.
fn lookup_bool(properties: &GVariantRef, key: &str) -> bool {
    let Some(value) = properties.look_up(&key) else {
        return false;
    };
    // The value of an `a{sv}` entry is a variant, which is unboxed.
    let inner = if value.get_type().as_str() == "v" {
        match value.get(0) {
            Some(inner) => inner,
            None => return false,
        }
    } else {
        value
    };
    inner.into_value::<bool>().unwrap_or(false)
}

/// One element of the `modes` array of a monitor, of type `(siiddada{sv})`.
/// None if it does not have that shape, which ends the loop in the C++.
fn mode_from_variant(mode: &GVariantRef) -> Option<MonitorMode> {
    let name_value = mode.get(0)?;
    let name = name_value.string_view()?.to_owned();
    let width = mode.get(1)?.into_value::<i32>().ok()?;
    let height = mode.get(2)?.into_value::<i32>().ok()?;
    // Index 3 is the refresh rate and index 4 the preferred scale. Neither is
    // stored, as in the C++.
    let scales_value = mode.get(5)?;
    let supported_scales = scales_value
        .children()
        .iter()
        .filter_map(|scale| scale.into_value::<f64>().ok())
        .collect();
    let properties = mode.get(6)?;
    let is_current = lookup_bool(&properties, "is-current");
    Some(MonitorMode {
        name,
        width,
        height,
        is_current,
        supported_scales,
    })
}

/// `GnomeDisplayConfig::Method`: the "method" parameter of
/// `ApplyMonitorsConfig()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    Verify = 0,
    Temporary = 1,
    #[default]
    Persistent = 2,
}

/// `GnomeDisplayConfig::LayoutMode`: how logical monitors are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutMode {
    /// The size of a logical monitor comes from its modes, scaled by the
    /// logical monitor scale.
    #[default]
    Logical = 1,
    /// The size of a logical monitor comes from its modes.
    Physical = 2,
}

/// `GnomeDisplayConfig::LayoutDirection`: monitors are laid out horizontally or
/// vertically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutDirection {
    Horizontal,
    Vertical,
}

/// `GnomeDisplayConfig::LayoutAlignment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutAlignment {
    Unknown,
    Start,
    Center,
    End,
}

/// `GnomeDisplayConfig::LayoutInfo`: what `Relayout()` needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutInfo {
    pub layout_mode: LayoutMode,
    pub direction: LayoutDirection,
    pub alignment: LayoutAlignment,
}

/// `GnomeDisplayConfig::MonitorMode`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MonitorMode {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub is_current: bool,
    pub supported_scales: Vec<f64>,
}

/// `GnomeDisplayConfig::MonitorInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    pub modes: Vec<MonitorMode>,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub is_primary: bool,
}

impl Default for MonitorInfo {
    fn default() -> Self {
        Self {
            modes: Vec::new(),
            x: 0,
            y: 0,
            scale: 1.0,
            is_primary: false,
        }
    }
}

impl MonitorInfo {
    /// Returns the first mode with `is_current` set, or `None`.
    pub fn get_current_mode(&self) -> Option<&MonitorMode> {
        self.modes.iter().find(|mode| mode.is_current)
    }
}

/// Which side of a monitor a layout size is for.
#[derive(Clone, Copy)]
enum Dimension {
    Width,
    Height,
}

/// `GnomeDisplayConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct GnomeDisplayConfig {
    /// The serial number returned by GNOME. GNOME checks it when a new config
    /// is applied, so that a stale config is not applied.
    pub serial: u32,
    /// If true, GNOME enforces that all monitors have the same scale.
    pub global_scale_required: bool,
    /// The "method" parameter for `ApplyMonitorsConfig()`.
    pub method: Method,
    /// The "layout-mode" property. Use `switch_layout_mode()` to change it, as
    /// that also recalculates the offsets.
    pub layout_mode: LayoutMode,
    /// The monitors, by connector name.
    pub monitors: BTreeMap<String, MonitorInfo>,
}

impl Default for GnomeDisplayConfig {
    fn default() -> Self {
        Self {
            serial: 0,
            global_scale_required: false,
            method: Method::Persistent,
            layout_mode: LayoutMode::Logical,
            monitors: BTreeMap::new(),
        }
    }
}

/// `ClampRound` of `base/numerics/safe_conversions.h`: rounds half away from
/// zero, and saturates. NaN becomes 0.
fn clamp_round(value: f64) -> i32 {
    value.round() as i32
}

impl GnomeDisplayConfig {
    /// Computes the screen ID for a monitor name. The name is the key of
    /// `monitors`.
    pub fn get_screen_id(monitor_name: &str) -> ScreenId {
        // The Mutter backend names its virtual monitors `Meta-$virtualId`,
        // where the id counts up from 0 and is recycled after the PipeWire
        // stream is destroyed.
        if let Some(rest) = monitor_name.strip_prefix("Meta-") {
            if let Some(screen_id) = string_to_int::<i64>(rest) {
                return screen_id;
            }
        }
        // Any other name uses the hash of the name. Adding 1 << 32 keeps it
        // apart from the `Meta-` ids, and fits in the 64-bit screen ID.
        let adjustment: i64 = 1 << 32;
        i64::from(persistent_hash(monitor_name.as_bytes())) + adjustment
    }

    /// Finds the monitor with `screen_id`, and returns its name and info.
    pub fn find_monitor(&self, screen_id: ScreenId) -> Option<(&String, &MonitorInfo)> {
        self.monitors
            .iter()
            .find(|(name, _)| Self::get_screen_id(name) == screen_id)
    }

    /// `FindMonitor()`, which allows changing the monitor.
    pub fn find_monitor_mut(&mut self, screen_id: ScreenId) -> Option<(&String, &mut MonitorInfo)> {
        self.monitors
            .iter_mut()
            .find(|(name, _)| Self::get_screen_id(name) == screen_id)
    }

    /// `AddMonitorFromVariant()`: adds the monitor of an entry of the
    /// `monitors` property of GetCurrentState(). An entry of the wrong type is
    /// ignored. A monitor with the same connector name replaces the old one.
    pub fn add_monitor_from_variant(&mut self, monitor: &GVariantRef) {
        if monitor.get_type().as_str() != MONITOR_FORMAT {
            return;
        }
        let (Some(identity), Some(modes_array)) = (monitor.get(0), monitor.get(1)) else {
            return;
        };
        let Some(connector) = identity
            .get(0)
            .and_then(|value| value.string_view().map(str::to_owned))
        else {
            return;
        };
        let mut info = MonitorInfo::default();
        for mode in modes_array.children() {
            let Some(mode) = mode_from_variant(&mode) else {
                break;
            };
            info.modes.push(mode);
        }
        // Each connector name is used as the identifier of the monitor in
        // ApplyMonitorsConfig(), so a new entry replaces the old one.
        self.monitors.insert(connector, info);
    }

    /// `AddLogicalMonitorFromVariant()`: sets the position, scale and primary
    /// flag of the monitor of an entry of the `logical_monitors` property. The
    /// monitor is created if it is not there yet. The entry must have exactly
    /// one monitor, and an entry of the wrong type is ignored.
    pub fn add_logical_monitor_from_variant(&mut self, logical_monitor: &GVariantRef) {
        if logical_monitor.get_type().as_str() != LOGICAL_MONITOR_FORMAT {
            return;
        }
        let Some(x) = logical_monitor
            .get(0)
            .and_then(|value| value.into_value::<i32>().ok())
        else {
            return;
        };
        let Some(y) = logical_monitor
            .get(1)
            .and_then(|value| value.into_value::<i32>().ok())
        else {
            return;
        };
        let Some(scale) = logical_monitor
            .get(2)
            .and_then(|value| value.into_value::<f64>().ok())
        else {
            return;
        };
        // Index 3 is the rotation, which is not stored, and index 6 the
        // properties.
        let Some(is_primary) = logical_monitor
            .get(4)
            .and_then(|value| value.into_value::<bool>().ok())
        else {
            return;
        };
        let Some(monitors) = logical_monitor.get(5) else {
            return;
        };
        // Each logical monitor has a single physical monitor.
        if monitors.size() != 1 {
            return;
        }
        let Some(connector) = monitors
            .get(0)
            .and_then(|entry| entry.get(0))
            .and_then(|value| value.string_view().map(str::to_owned))
        else {
            return;
        };
        let info = self.monitors.entry(connector).or_default();
        info.x = x;
        info.y = y;
        info.scale = scale;
        info.is_primary = is_primary;
    }

    /// `BuildMonitorsConfigParameters()`: the parameters of
    /// `ApplyMonitorsConfig()`, of type `(uua(iiduba(ssa{sv}))a{sv})`. A
    /// monitor with no current mode is left out, so GNOME disables it.
    pub fn build_monitors_config_parameters(&self) -> Result<GVariantRef, Loggable> {
        let mut logical_monitors = Vec::new();
        for (name, monitor) in &self.monitors {
            let Some(mode) = monitor.get_current_mode() else {
                continue;
            };
            let no_properties = GVariantRef::new_array(&Type::new("{sv}"), Vec::new())?;
            let mode_entry = GVariantRef::new_tuple(vec![
                GVariantRef::from_value(name)?,
                GVariantRef::from_value(&mode.name)?,
                no_properties,
            ]);
            let monitor_list = GVariantRef::new_array(&Type::new("(ssa{sv})"), vec![mode_entry])?;
            logical_monitors.push(GVariantRef::new_tuple(vec![
                GVariantRef::from_value(&monitor.x)?,
                GVariantRef::from_value(&monitor.y)?,
                GVariantRef::from_value(&monitor.scale)?,
                // No rotation or reflection.
                GVariantRef::from_value(&0u32)?,
                GVariantRef::from_value(&monitor.is_primary)?,
                monitor_list,
            ]));
        }
        let logical_monitors =
            GVariantRef::new_array(&Type::new("(iiduba(ssa{sv}))"), logical_monitors)?;

        let layout_mode_entry = GVariantRef::new_dict_entry(
            GVariantRef::from_value(&"layout-mode")?,
            GVariantRef::new_variant(GVariantRef::from_value(&(self.layout_mode as u32))?),
        )?;
        let properties = GVariantRef::new_array(&Type::new("{sv}"), vec![layout_mode_entry])?;

        Ok(GVariantRef::new_tuple(vec![
            GVariantRef::from_value(&self.serial)?,
            GVariantRef::from_value(&(self.method as u32))?,
            logical_monitors,
            properties,
        ]))
    }

    /// Switches to `new_layout_mode`, and recalculates the monitor offsets.
    pub fn switch_layout_mode(&mut self, new_layout_mode: LayoutMode) {
        if self.layout_mode != new_layout_mode {
            let mut info = self.get_layout_info();
            info.layout_mode = new_layout_mode;
            self.relayout(info);
        }
    }

    /// Relayouts the monitors. Closes the gaps between them and removes the
    /// overlaps. The direction and alignment are kept. Only horizontal and
    /// vertical layouts are supported.
    ///
    /// Typical usage: get the layout info with `get_layout_info()` before a
    /// monitor is resized, then call this with that info.
    pub fn relayout(&mut self, layout_info: LayoutInfo) {
        if self.monitors.len() <= 1 {
            // With one monitor the offset is always (0, 0).
            self.layout_mode = layout_info.layout_mode;
            return;
        }
        if layout_info.direction == LayoutDirection::Vertical {
            self.pack_vertically(layout_info.layout_mode, layout_info.alignment);
        } else {
            self.transpose();
            self.pack_vertically(layout_info.layout_mode, layout_info.alignment);
            self.transpose();
        }
        self.normalize_monitor_offsets();
    }

    /// Removes all monitors that have no current mode.
    pub fn remove_invalid_monitors(&mut self) {
        self.monitors
            .retain(|_, monitor| monitor.get_current_mode().is_some());
    }

    /// The layout info of the current layout.
    pub fn get_layout_info(&self) -> LayoutInfo {
        let direction = self.get_layout_direction();
        LayoutInfo {
            layout_mode: self.layout_mode,
            direction,
            alignment: self.get_layout_alignment(direction),
        }
    }

    fn get_layout_direction(&self) -> LayoutDirection {
        let mut iter = self.monitors.values();
        let (Some(monitor1), Some(monitor2)) = (iter.next(), iter.next()) else {
            return LayoutDirection::Horizontal;
        };
        // Determines the layout of the first two monitors, as the X11 CRTC
        // resizer does.
        let left1 = monitor1.x;
        let right1 = left1.saturating_add(self.get_layout_size(monitor1, Dimension::Width));
        let left2 = monitor2.x;
        let right2 = left2.saturating_add(self.get_layout_size(monitor2, Dimension::Width));
        if right1 > left2 && right2 > left1 {
            LayoutDirection::Vertical
        } else {
            LayoutDirection::Horizontal
        }
    }

    /// The alignment of the monitors in `direction`. The C++ transposes the
    /// monitors for a horizontal layout, and transposes them back. Here the
    /// axes are picked instead, which gives the same numbers.
    fn get_layout_alignment(&self, direction: LayoutDirection) -> LayoutAlignment {
        let Some((_, first_monitor)) = self.monitors.iter().next() else {
            return LayoutAlignment::Unknown;
        };
        let transposed = direction == LayoutDirection::Horizontal;
        // The position and the size along the layout axis.
        let axis = |monitor: &MonitorInfo| -> (i32, i32) {
            if transposed {
                (monitor.y, self.get_layout_size(monitor, Dimension::Height))
            } else {
                (monitor.x, self.get_layout_size(monitor, Dimension::Width))
            }
        };

        let mut is_left_aligned = true;
        let mut is_middle_aligned = true;
        let mut is_right_aligned = true;
        let (first_left, first_width) = axis(first_monitor);
        let first_middle = first_left.saturating_add(first_width / 2);
        let first_right = first_left.saturating_add(first_width);
        for monitor in self.monitors.values() {
            let (left, width) = axis(monitor);
            let middle = left.saturating_add(width / 2);
            let right = left.saturating_add(width);
            if left != first_left {
                is_left_aligned = false;
            }
            if middle.abs_diff(first_middle) > 1 {
                is_middle_aligned = false;
            }
            if right != first_right {
                is_right_aligned = false;
            }
        }
        if is_left_aligned {
            LayoutAlignment::Start
        } else if is_middle_aligned {
            LayoutAlignment::Center
        } else if is_right_aligned {
            LayoutAlignment::End
        } else {
            LayoutAlignment::Unknown
        }
    }

    /// Stacks the monitors vertically without gaps, for `new_layout_mode`. If
    /// they are not all right-aligned, they are placed against the left edge.
    /// On return the layout mode is `new_layout_mode`.
    fn pack_vertically(&mut self, new_layout_mode: LayoutMode, alignment: LayoutAlignment) {
        // Sort by y, then place the monitors in that order.
        let mut order: Vec<(String, i32)> = self
            .monitors
            .iter()
            .map(|(name, monitor)| (name.clone(), monitor.y))
            .collect();
        order.sort_by_key(|(_, y)| *y);

        // The layout sizes depend on the layout mode, which is set first.
        self.layout_mode = new_layout_mode;
        let mut current_y: i32 = 0;
        for (name, _) in order {
            let Some(monitor) = self.monitors.get(&name) else {
                continue;
            };
            let height = self.get_layout_size(monitor, Dimension::Height);
            let layout_width = self.get_layout_size(monitor, Dimension::Width);
            let x = match alignment {
                LayoutAlignment::Start => 0,
                LayoutAlignment::Center => layout_width.saturating_neg() / 2,
                LayoutAlignment::End => layout_width.saturating_neg(),
                // Left-aligned if no other alignment is detected.
                LayoutAlignment::Unknown => 0,
            };
            let y = current_y;
            current_y = current_y.saturating_add(height);
            if let Some(monitor) = self.monitors.get_mut(&name) {
                monitor.x = x;
                monitor.y = y;
            }
        }
    }

    /// Swaps x and y of every monitor, and the width and height of every mode.
    /// This lets the vertical code be used for horizontal layouts.
    fn transpose(&mut self) {
        for monitor in self.monitors.values_mut() {
            std::mem::swap(&mut monitor.x, &mut monitor.y);
            for mode in &mut monitor.modes {
                std::mem::swap(&mut mode.width, &mut mode.height);
            }
        }
    }

    /// Moves all monitors so that the top-left corner of their bounding box is
    /// at (0, 0).
    fn normalize_monitor_offsets(&mut self) {
        let mut bounding_box = Rect::default();
        for monitor in self.monitors.values() {
            bounding_box.union(&Rect::from_xywh(
                monitor.x,
                monitor.y,
                self.get_layout_size(monitor, Dimension::Width),
                self.get_layout_size(monitor, Dimension::Height),
            ));
        }
        let adjust_x = bounding_box.x().saturating_neg();
        let adjust_y = bounding_box.y().saturating_neg();
        if adjust_x == 0 && adjust_y == 0 {
            return;
        }
        for monitor in self.monitors.values_mut() {
            monitor.x = monitor.x.saturating_add(adjust_x);
            monitor.y = monitor.y.saturating_add(adjust_y);
        }
    }

    /// The width or height of `monitor` for the current layout mode. The result
    /// is in physical pixels for the physical layout, and in density-independent
    /// pixels for the logical one. A monitor with no current mode has size 0.
    fn get_layout_size(&self, monitor: &MonitorInfo, dimension: Dimension) -> i32 {
        let Some(mode) = monitor.get_current_mode() else {
            return 0;
        };
        let size = match dimension {
            Dimension::Width => mode.width,
            Dimension::Height => mode.height,
        };
        let divisor = if self.layout_mode == LayoutMode::Logical {
            monitor.scale
        } else {
            1.0
        };
        clamp_round(f64::from(size) / divisor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoting_host_s4::linux::gvariant_ref::ToGVariant;

    /// `CreateMonitorInfo` of `test_util.cc`, with its default supported scales.
    fn create_monitor_info(x: i32, y: i32, width: i32, height: i32, scale: f64) -> MonitorInfo {
        MonitorInfo {
            modes: vec![MonitorMode {
                name: String::new(),
                width,
                height,
                is_current: true,
                supported_scales: vec![1.0, 1.5, 2.0, 2.5, 3.0],
            }],
            x,
            y,
            scale,
            is_primary: false,
        }
    }

    fn monitors(entries: &[(&str, MonitorInfo)]) -> BTreeMap<String, MonitorInfo> {
        entries
            .iter()
            .map(|(name, info)| ((*name).to_string(), info.clone()))
            .collect()
    }

    #[test]
    fn get_screen_id() {
        assert_eq!(GnomeDisplayConfig::get_screen_id("Meta-0"), 0);
        assert_eq!(GnomeDisplayConfig::get_screen_id("Meta-123"), 123);
        assert_eq!(
            GnomeDisplayConfig::get_screen_id("Meta-123"),
            GnomeDisplayConfig::get_screen_id("Meta-123")
        );
        assert_ne!(
            GnomeDisplayConfig::get_screen_id("Meta-123"),
            GnomeDisplayConfig::get_screen_id("SomeMonitor")
        );
        assert_eq!(
            GnomeDisplayConfig::get_screen_id("SomeMonitor"),
            GnomeDisplayConfig::get_screen_id("SomeMonitor")
        );
        assert_ne!(
            GnomeDisplayConfig::get_screen_id("SomeMonitor"),
            GnomeDisplayConfig::get_screen_id("SomeOtherMonitor")
        );
    }

    #[test]
    fn hashed_screen_ids_are_above_the_meta_ids() {
        let id = GnomeDisplayConfig::get_screen_id("SomeMonitor");
        assert!(id >= 1 << 32);
        assert!(id < (1 << 32) + (1 << 32));
    }

    #[test]
    fn find_monitor() {
        let mut config = GnomeDisplayConfig::default();
        config
            .monitors
            .insert("Meta-0".to_string(), MonitorInfo::default());
        config
            .monitors
            .insert("Other-1".to_string(), MonitorInfo::default());
        let other_1_id = GnomeDisplayConfig::get_screen_id("Other-1");
        let found = config.find_monitor_mut(0).map(|(name, _)| name.clone());
        assert_eq!(found.as_deref(), Some("Meta-0"));
        let found = config
            .find_monitor_mut(other_1_id)
            .map(|(name, _)| name.clone());
        assert_eq!(found.as_deref(), Some("Other-1"));
        // A monitor that does not exist.
        assert!(config.find_monitor_mut(12345).is_none());
        assert!(config.find_monitor(12345).is_none());
    }

    #[test]
    fn remove_invalid_monitors() {
        let mut config = GnomeDisplayConfig::default();
        config.monitors.insert(
            "valid-monitor".to_string(),
            create_monitor_info(0, 0, 100, 100, 1.0),
        );
        config
            .monitors
            .insert("invalid-monitor".to_string(), MonitorInfo::default());
        config.remove_invalid_monitors();
        assert_eq!(config.monitors.len(), 1);
        assert!(config.monitors.contains_key("valid-monitor"));
        assert!(!config.monitors.contains_key("invalid-monitor"));
    }

    /// `LayoutInfoTestCase`.
    struct LayoutCase {
        name: &'static str,
        physical: BTreeMap<String, MonitorInfo>,
        logical: BTreeMap<String, MonitorInfo>,
        direction: LayoutDirection,
        alignment: LayoutAlignment,
    }

    impl LayoutCase {
        fn monitors_for(&self, mode: LayoutMode) -> &BTreeMap<String, MonitorInfo> {
            if mode == LayoutMode::Physical {
                &self.physical
            } else {
                &self.logical
            }
        }
    }

    fn layout_cases() -> Vec<LayoutCase> {
        use LayoutAlignment as A;
        use LayoutDirection as D;
        vec![
            LayoutCase {
                name: "horizontal_start_aligned",
                physical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(100, 0, 100, 100, 2.0)),
                ]),
                logical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(50, 0, 100, 100, 2.0)),
                ]),
                direction: D::Horizontal,
                alignment: A::Start,
            },
            LayoutCase {
                name: "horizontal_center_aligned",
                physical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 200, 2.0)),
                    ("Meta-1", create_monitor_info(100, 50, 100, 100, 2.0)),
                ]),
                logical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 200, 2.0)),
                    ("Meta-1", create_monitor_info(50, 25, 100, 100, 2.0)),
                ]),
                direction: D::Horizontal,
                alignment: A::Center,
            },
            LayoutCase {
                name: "horizontal_end_aligned",
                physical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(100, 50, 100, 50, 2.0)),
                ]),
                logical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(50, 25, 100, 50, 2.0)),
                ]),
                direction: D::Horizontal,
                alignment: A::End,
            },
            LayoutCase {
                name: "vertical_start_aligned",
                physical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(0, 100, 100, 100, 2.0)),
                ]),
                logical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(0, 50, 100, 100, 2.0)),
                ]),
                direction: D::Vertical,
                alignment: A::Start,
            },
            LayoutCase {
                name: "vertical_center_aligned",
                physical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 200, 100, 2.0)),
                    ("Meta-1", create_monitor_info(50, 100, 100, 100, 2.0)),
                ]),
                logical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 200, 100, 2.0)),
                    ("Meta-1", create_monitor_info(25, 50, 100, 100, 2.0)),
                ]),
                direction: D::Vertical,
                alignment: A::Center,
            },
            LayoutCase {
                name: "vertical_end_aligned",
                physical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(50, 100, 50, 100, 2.0)),
                ]),
                logical: monitors(&[
                    ("Meta-0", create_monitor_info(0, 0, 100, 100, 2.0)),
                    ("Meta-1", create_monitor_info(25, 50, 50, 100, 2.0)),
                ]),
                direction: D::Vertical,
                alignment: A::End,
            },
        ]
    }

    const MODES: [LayoutMode; 2] = [LayoutMode::Logical, LayoutMode::Physical];

    #[test]
    fn get_layout_info() {
        for mode in MODES {
            for case in layout_cases() {
                let config = GnomeDisplayConfig {
                    layout_mode: mode,
                    monitors: case.monitors_for(mode).clone(),
                    ..Default::default()
                };
                let info = config.get_layout_info();
                assert_eq!(info.layout_mode, mode, "{}", case.name);
                assert_eq!(info.direction, case.direction, "{}", case.name);
                assert_eq!(info.alignment, case.alignment, "{}", case.name);
            }
        }
    }

    #[test]
    fn switch_layout_mode() {
        for to_mode in MODES {
            let from_mode = if to_mode == LayoutMode::Physical {
                LayoutMode::Logical
            } else {
                LayoutMode::Physical
            };
            for case in layout_cases() {
                let mut config = GnomeDisplayConfig {
                    layout_mode: from_mode,
                    monitors: case.monitors_for(from_mode).clone(),
                    ..Default::default()
                };
                config.switch_layout_mode(to_mode);
                let info = config.get_layout_info();
                assert_eq!(
                    &config.monitors,
                    case.monitors_for(to_mode),
                    "{}",
                    case.name
                );
                assert_eq!(info.layout_mode, to_mode, "{}", case.name);
                assert_eq!(info.direction, case.direction, "{}", case.name);
                assert_eq!(info.alignment, case.alignment, "{}", case.name);
            }
        }
    }

    #[test]
    fn relayout_closes_gaps() {
        for mode in MODES {
            for case in layout_cases() {
                let expected = case.monitors_for(mode).clone();
                let mut config = GnomeDisplayConfig {
                    layout_mode: mode,
                    monitors: expected.clone(),
                    ..Default::default()
                };
                let info = config.get_layout_info();
                if let Some(m) = config.monitors.get_mut("Meta-1") {
                    m.x += 10;
                    m.y += 10;
                }
                config.relayout(info);
                assert_eq!(config.monitors, expected, "{}", case.name);
            }
        }
    }

    #[test]
    fn relayout_removes_overlaps() {
        for mode in MODES {
            for case in layout_cases() {
                let expected = case.monitors_for(mode).clone();
                let mut config = GnomeDisplayConfig {
                    layout_mode: mode,
                    monitors: expected.clone(),
                    ..Default::default()
                };
                let info = config.get_layout_info();
                if let Some(m) = config.monitors.get_mut("Meta-1") {
                    m.x -= 10;
                    m.y -= 10;
                }
                config.relayout(info);
                assert_eq!(config.monitors, expected, "{}", case.name);
            }
        }
    }

    #[test]
    fn relayout_restores_layout() {
        for mode in MODES {
            for case in layout_cases() {
                let expected = case.monitors_for(mode).clone();
                let mut config = GnomeDisplayConfig {
                    layout_mode: mode,
                    monitors: expected.clone(),
                    ..Default::default()
                };
                let info = config.get_layout_info();
                if let Some(m) = config.monitors.get_mut("Meta-1") {
                    m.x = 0;
                    m.y = 0;
                }
                config.relayout(info);
                assert_eq!(config.monitors, expected, "{}", case.name);
            }
        }
    }

    /// A GVariant of a basic type, from a Rust value.
    fn gv<T: ToGVariant>(value: T) -> GVariantRef {
        GVariantRef::from_value(&value).unwrap()
    }

    /// A dictionary entry of `a{sv}`, with the value boxed in a variant.
    fn property(key: &str, value: GVariantRef) -> GVariantRef {
        GVariantRef::new_dict_entry(gv(key), GVariantRef::new_variant(value)).unwrap()
    }

    /// A `(siiddada{sv})` mode, as in the `modes` array of GetCurrentState().
    fn mode_variant(
        name: &str,
        width: i32,
        height: i32,
        is_current: bool,
        scales: &[f64],
    ) -> GVariantRef {
        let scales: Vec<GVariantRef> = scales.iter().map(|scale| gv(*scale)).collect();
        let mut properties = Vec::new();
        if is_current {
            properties.push(property("is-current", gv(true)));
        }
        GVariantRef::new_tuple(vec![
            gv(name),
            gv(width),
            gv(height),
            gv(60.0),
            gv(1.0),
            GVariantRef::new_array(&Type::new("d"), scales).unwrap(),
            GVariantRef::new_array(&Type::new("{sv}"), properties).unwrap(),
        ])
    }

    /// The identity `(ssss)` of a physical monitor.
    fn identity(connector: &str) -> GVariantRef {
        GVariantRef::new_tuple(vec![
            gv(connector),
            gv("Vendor"),
            gv("Product"),
            gv("Serial"),
        ])
    }

    /// An entry of the `monitors` property, of type `((ssss)a(siiddada{sv})a{sv})`.
    fn monitor_variant(connector: &str, modes: Vec<GVariantRef>) -> GVariantRef {
        GVariantRef::new_tuple(vec![
            identity(connector),
            GVariantRef::new_array(&Type::new("(siiddada{sv})"), modes).unwrap(),
            GVariantRef::new_array(&Type::new("{sv}"), Vec::new()).unwrap(),
        ])
    }

    /// An entry of the `logical_monitors` property, of type
    /// `(iiduba(ssss)a{sv})`, with one physical monitor per connector.
    fn logical_monitor_variant(
        x: i32,
        y: i32,
        scale: f64,
        is_primary: bool,
        connectors: &[&str],
    ) -> GVariantRef {
        let monitors: Vec<GVariantRef> = connectors.iter().map(|c| identity(c)).collect();
        GVariantRef::new_tuple(vec![
            gv(x),
            gv(y),
            gv(scale),
            gv(0u32),
            gv(is_primary),
            GVariantRef::new_array(&Type::new("(ssss)"), monitors).unwrap(),
            GVariantRef::new_array(&Type::new("{sv}"), Vec::new()).unwrap(),
        ])
    }

    #[test]
    fn add_monitor_from_variant_reads_modes() {
        let mut config = GnomeDisplayConfig::default();
        config.add_monitor_from_variant(&monitor_variant(
            "DUMMY0",
            vec![
                mode_variant("1920x1080", 1920, 1080, false, &[1.0]),
                mode_variant("1024x768", 1024, 768, true, &[1.0, 2.0]),
            ],
        ));
        let monitor = &config.monitors["DUMMY0"];
        assert_eq!(monitor.modes.len(), 2);
        assert_eq!(monitor.modes[0].name, "1920x1080");
        assert_eq!(monitor.modes[0].width, 1920);
        assert_eq!(monitor.modes[0].height, 1080);
        assert!(!monitor.modes[0].is_current);
        assert_eq!(monitor.modes[1].name, "1024x768");
        assert!(monitor.modes[1].is_current);
        assert_eq!(monitor.modes[1].supported_scales, vec![1.0, 2.0]);
        assert_eq!(monitor.get_current_mode().map(|m| m.width), Some(1024));
        assert_eq!(
            (monitor.x, monitor.y, monitor.scale, monitor.is_primary),
            (0, 0, 1.0, false)
        );
    }

    #[test]
    fn add_monitor_from_variant_replaces_the_monitor() {
        let mut config = GnomeDisplayConfig::default();
        config.add_monitor_from_variant(&monitor_variant(
            "DUMMY0",
            vec![mode_variant("a", 1, 1, true, &[])],
        ));
        config.add_monitor_from_variant(&monitor_variant(
            "DUMMY0",
            vec![mode_variant("b", 2, 2, true, &[])],
        ));
        assert_eq!(config.monitors.len(), 1);
        assert_eq!(config.monitors["DUMMY0"].modes.len(), 1);
        assert_eq!(config.monitors["DUMMY0"].modes[0].name, "b");
    }

    #[test]
    fn add_variant_ignores_wrong_type() {
        let mut config = GnomeDisplayConfig::default();
        config.add_monitor_from_variant(&gv(5i32));
        config.add_logical_monitor_from_variant(&gv(5i32));
        assert!(config.monitors.is_empty());
    }

    #[test]
    fn add_logical_monitor_sets_position() {
        let mut config = GnomeDisplayConfig::default();
        config.add_monitor_from_variant(&monitor_variant(
            "DUMMY0",
            vec![mode_variant("m", 100, 200, true, &[])],
        ));
        config.add_logical_monitor_from_variant(&logical_monitor_variant(
            10,
            20,
            2.0,
            true,
            &["DUMMY0"],
        ));
        let monitor = &config.monitors["DUMMY0"];
        assert_eq!(
            (monitor.x, monitor.y, monitor.scale, monitor.is_primary),
            (10, 20, 2.0, true)
        );
        assert_eq!(monitor.modes.len(), 1);
    }

    #[test]
    fn add_logical_monitor_creates_missing_monitor() {
        let mut config = GnomeDisplayConfig::default();
        config.add_logical_monitor_from_variant(&logical_monitor_variant(
            0,
            0,
            1.0,
            false,
            &["DUMMY1"],
        ));
        assert_eq!(config.monitors.len(), 1);
        assert!(config.monitors["DUMMY1"].modes.is_empty());
    }

    #[test]
    fn add_logical_monitor_needs_one_monitor() {
        let mut config = GnomeDisplayConfig::default();
        config.add_logical_monitor_from_variant(&logical_monitor_variant(
            0,
            0,
            1.0,
            false,
            &["A", "B"],
        ));
        config.add_logical_monitor_from_variant(&logical_monitor_variant(0, 0, 1.0, false, &[]));
        assert!(config.monitors.is_empty());
    }

    #[test]
    fn build_monitors_config_parameters() {
        let mut config = GnomeDisplayConfig {
            serial: 7,
            method: Method::Temporary,
            layout_mode: LayoutMode::Physical,
            ..Default::default()
        };
        config.monitors.insert(
            "Meta-0".to_string(),
            create_monitor_info(10, 20, 100, 200, 2.0),
        );
        // A disabled monitor is left out.
        config
            .monitors
            .insert("Disabled".to_string(), MonitorInfo::default());

        let params = config.build_monitors_config_parameters().unwrap();
        assert_eq!(params.get_type().as_str(), "(uua(iiduba(ssa{sv}))a{sv})");
        assert_eq!(params.get(0).unwrap().into_value::<u32>().unwrap(), 7);
        assert_eq!(params.get(1).unwrap().into_value::<u32>().unwrap(), 1);

        let logical = params.get(2).unwrap();
        assert_eq!(logical.size(), 1);
        let entry = logical.get(0).unwrap();
        assert_eq!(entry.get(0).unwrap().into_value::<i32>().unwrap(), 10);
        assert_eq!(entry.get(1).unwrap().into_value::<i32>().unwrap(), 20);
        assert_eq!(entry.get(2).unwrap().into_value::<f64>().unwrap(), 2.0);
        assert_eq!(entry.get(3).unwrap().into_value::<u32>().unwrap(), 0);
        assert!(!entry.get(4).unwrap().into_value::<bool>().unwrap());
        let monitor_list = entry.get(5).unwrap();
        assert_eq!(monitor_list.size(), 1);
        let mode = monitor_list.get(0).unwrap();
        assert_eq!(mode.get(0).unwrap().string_view(), Some("Meta-0"));
        assert_eq!(mode.get(1).unwrap().string_view(), Some(""));

        let properties = params.get(3).unwrap();
        assert_eq!(properties.size(), 1);
        let layout_mode = properties.get(0).unwrap();
        assert_eq!(
            layout_mode.get(0).unwrap().string_view(),
            Some("layout-mode")
        );
        let value = layout_mode.get(1).unwrap().get(0).unwrap();
        assert_eq!(value.into_value::<u32>().unwrap(), 2);
    }
}
