// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/platform/wayland/host/wayland_serial_tracker.h` and `.cc`: the
//! serial numbers of Wayland events, with the time at which each arrived.
//!
//! C++ reads `base::TimeTicks::Now()`. Here the clock is a
//! [`chromium_base::time::Clock`] that the caller passes in, so that tests
//! can move it. The `operator<<` of `base::TimeDelta` prints the value in
//! seconds with the precision of C++ `ostream`, followed by " s".

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `wl::SerialType`: the kinds of event that carry a serial.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SerialType {
    MouseEnter,
    MousePress,
    TouchPress,
    KeyPress,
    KeyEnter,
}

impl SerialType {
    /// `SerialType::kMaxValue`.
    pub const MAX_VALUE: SerialType = SerialType::KeyEnter;

    /// Every kind, in the order of the enum.
    pub const ALL: [SerialType; 5] = [
        SerialType::MouseEnter,
        SerialType::MousePress,
        SerialType::TouchPress,
        SerialType::KeyPress,
        SerialType::KeyEnter,
    ];
}

/// `wl::Serial`: a serial, its kind and the time since the tracker was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Serial {
    pub value: u32,
    pub type_: SerialType,
    pub timestamp: TimeDelta,
}

/// `wl::SerialTracker`: the latest serial of each kind.
pub struct SerialTracker {
    clock: Rc<dyn Clock>,
    base_time: TimeTicks,
    // Every kind has an entry, as in the C++ flat map.
    serials: BTreeMap<SerialType, Option<Serial>>,
}

impl SerialTracker {
    /// Makes a tracker whose times are measured from `clock.now_ticks()`.
    pub fn new(clock: Rc<dyn Clock>) -> Self {
        let base_time = clock.now_ticks();
        let serials = SerialType::ALL.iter().map(|&t| (t, None)).collect();
        SerialTracker {
            clock,
            base_time,
            serials,
        }
    }

    /// Updates the serial for `type_`.
    pub fn update_serial(&mut self, type_: SerialType, serial: u32) {
        let timestamp = self.clock.now_ticks() - self.base_time;
        self.serials.insert(
            type_,
            Some(Serial {
                value: serial,
                type_,
                timestamp,
            }),
        );
    }

    /// Unsets the serial for `type_`.
    pub fn reset_serial(&mut self, type_: SerialType) {
        self.serials.insert(type_, None);
    }

    /// Returns the current serial for `type_`, if any.
    pub fn get_serial(&self, type_: SerialType) -> Option<Serial> {
        self.serials.get(&type_).copied().flatten()
    }

    /// Returns the most recent serial among `types`, if any. The first of
    /// two serials with the same time is kept.
    ///
    /// # Panics
    ///
    /// Panics if `types` is empty, as the `CHECK` of C++ does.
    pub fn get_serial_of(&self, types: &[SerialType]) -> Option<Serial> {
        assert!(!types.is_empty(), "GetSerial needs at least one type");
        let mut most_recent: Option<Serial> = None;
        for &type_ in types {
            if let Some(serial) = self.get_serial(type_) {
                let replace = match most_recent {
                    None => true,
                    Some(recent) => serial.timestamp > recent.timestamp,
                };
                if replace {
                    most_recent = Some(serial);
                }
            }
        }
        most_recent
    }

    /// Unsets every serial.
    pub fn clear_for_testing(&mut self) {
        for type_ in SerialType::ALL {
            self.reset_serial(type_);
        }
    }

    /// Describes the serials, with the same text as C++ `ToString()`.
    pub fn to_string_description(&self) -> String {
        let mut out = String::new();
        let parts = [
            (SerialType::MouseEnter, "mouse_enter: "),
            (SerialType::MousePress, ", mouse_press: "),
            (SerialType::TouchPress, ", touch_press: "),
            (SerialType::KeyPress, ", key_press: "),
            (SerialType::KeyEnter, ", key_enter: "),
        ];
        for (type_, label) in parts {
            out.push_str(label);
            match self.get_serial(type_) {
                None => out.push_str("<none>"),
                Some(serial) => {
                    out.push_str("tracker_id=");
                    out.push_str(&serial.value.to_string());
                    out.push_str(", time=");
                    out.push_str(&format_time_delta(serial.timestamp));
                }
            }
        }
        out
    }
}

/// `operator<<(std::ostream&, base::TimeDelta)`: the seconds as an `ostream`
/// prints a double (like `%g` with six digits), then " s".
pub fn format_time_delta(delta: TimeDelta) -> String {
    format!("{} s", format_g6(delta.in_secs_f64()))
}

/// Formats `value` like C `%g` with the default precision of six digits.
fn format_g6(value: f64) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_string();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    // The exponent after rounding to six significant digits decides the form.
    let scientific = format!("{:.5e}", value);
    let (mantissa, exponent) = match scientific.split_once('e') {
        Some(parts) => parts,
        None => return scientific,
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..6).contains(&exponent) {
        let mantissa = trim_fraction_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", mantissa, sign, exponent.unsigned_abs())
    } else {
        let precision = (5 - exponent).max(0) as usize;
        trim_fraction_zeros(&format!("{:.*}", precision, value))
    }
}

/// Removes trailing zeros after the decimal point, and the point itself if
/// nothing follows it.
fn trim_fraction_zeros(text: &str) -> String {
    if !text.contains('.') {
        return text.to_string();
    }
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;

    #[test]
    fn basics() {
        let clock: Rc<dyn Clock> = Rc::new(TaskQueue::default());
        let mut serial_tracker = SerialTracker::new(clock);
        // Ensure it is initialized as expected.
        assert!(serial_tracker.get_serial(SerialType::MouseEnter).is_none());
        assert!(serial_tracker.get_serial(SerialType::MousePress).is_none());
        assert!(serial_tracker.get_serial(SerialType::TouchPress).is_none());
        assert!(serial_tracker.get_serial(SerialType::KeyPress).is_none());

        // Update MouseEnter serial and ensure its properly returned when queried.
        serial_tracker.update_serial(SerialType::MouseEnter, 1);
        let serial = serial_tracker.get_serial(SerialType::MouseEnter);
        let serial = serial.expect("MouseEnter serial is set");
        assert_eq!(1, serial.value);
        assert_eq!(SerialType::MouseEnter, serial.type_);

        // Ensure other entries keep unchanged.
        assert!(serial_tracker.get_serial(SerialType::MousePress).is_none());
        assert!(serial_tracker.get_serial(SerialType::TouchPress).is_none());
        assert!(serial_tracker.get_serial(SerialType::KeyPress).is_none());

        // Verify ResetSerial works.
        serial_tracker.reset_serial(SerialType::MouseEnter);
        assert!(serial_tracker.get_serial(SerialType::MouseEnter).is_none());

        // Update MousePress serial and ensure its properly returned when queried.
        serial_tracker.update_serial(SerialType::MousePress, 2);
        let serial = serial_tracker.get_serial(SerialType::MousePress);
        let serial = serial.expect("MousePress serial is set");
        assert_eq!(2, serial.value);
        assert_eq!(SerialType::MousePress, serial.type_);

        // Ensure other entries keep unchanged.
        assert!(serial_tracker.get_serial(SerialType::MouseEnter).is_none());
        assert!(serial_tracker.get_serial(SerialType::TouchPress).is_none());
        assert!(serial_tracker.get_serial(SerialType::KeyPress).is_none());

        // Verify subsequent UpdateSerial calls properly overwrites previously set
        // values.
        serial_tracker.update_serial(SerialType::MousePress, 3);
        let serial = serial_tracker.get_serial(SerialType::MousePress);
        let serial = serial.expect("MousePress serial is set");
        assert_eq!(3, serial.value);
        assert_eq!(SerialType::MousePress, serial.type_);

        // Ensure other entries keep unchanged.
        assert!(serial_tracker.get_serial(SerialType::MouseEnter).is_none());
        assert!(serial_tracker.get_serial(SerialType::TouchPress).is_none());
        assert!(serial_tracker.get_serial(SerialType::KeyPress).is_none());
    }

    // Verifies GetSerial() behaves correctly when multiple values are set and
    // queried.
    #[test]
    fn queries() {
        let queue = TaskQueue::default();
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        let mut serial_tracker = SerialTracker::new(clock);

        serial_tracker.update_serial(SerialType::MouseEnter, 1);
        queue.fast_forward_by(TimeDelta::from_millis(100));
        serial_tracker.update_serial(SerialType::MousePress, 2);
        queue.fast_forward_by(TimeDelta::from_millis(100));
        serial_tracker.update_serial(SerialType::TouchPress, 3);
        queue.fast_forward_by(TimeDelta::from_millis(100));
        serial_tracker.update_serial(SerialType::KeyPress, 4);

        fn check(tracker: &SerialTracker, types: &[SerialType], value: u32, type_: SerialType) {
            let serial = tracker.get_serial_of(types);
            let serial = serial.expect("a serial is set");
            assert_eq!(value, serial.value);
            assert_eq!(type_, serial.type_);
        }

        check(
            &serial_tracker,
            &[SerialType::MouseEnter, SerialType::MousePress],
            2,
            SerialType::MousePress,
        );
        check(
            &serial_tracker,
            &[SerialType::MousePress, SerialType::MouseEnter],
            2,
            SerialType::MousePress,
        );
        check(
            &serial_tracker,
            &[
                SerialType::MousePress,
                SerialType::MouseEnter,
                SerialType::TouchPress,
            ],
            3,
            SerialType::TouchPress,
        );
        check(
            &serial_tracker,
            &[
                SerialType::MousePress,
                SerialType::MouseEnter,
                SerialType::KeyPress,
            ],
            4,
            SerialType::KeyPress,
        );

        serial_tracker.reset_serial(SerialType::MouseEnter);
        serial_tracker.reset_serial(SerialType::TouchPress);
        assert!(serial_tracker
            .get_serial_of(&[SerialType::MouseEnter, SerialType::TouchPress])
            .is_none());

        check(
            &serial_tracker,
            &[SerialType::TouchPress, SerialType::MousePress],
            2,
            SerialType::MousePress,
        );
        check(
            &serial_tracker,
            &[
                SerialType::TouchPress,
                SerialType::MousePress,
                SerialType::KeyPress,
            ],
            4,
            SerialType::KeyPress,
        );
    }

    #[test]
    fn clear_for_testing_unsets_every_kind() {
        let clock: Rc<dyn Clock> = Rc::new(TaskQueue::default());
        let mut serial_tracker = SerialTracker::new(clock);
        for (i, type_) in SerialType::ALL.into_iter().enumerate() {
            serial_tracker.update_serial(type_, i as u32 + 1);
        }
        serial_tracker.clear_for_testing();
        for type_ in SerialType::ALL {
            assert!(serial_tracker.get_serial(type_).is_none());
        }
    }

    #[test]
    fn to_string_lists_every_kind() {
        let queue = TaskQueue::default();
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        let mut serial_tracker = SerialTracker::new(clock);
        assert_eq!(
            "mouse_enter: <none>, mouse_press: <none>, touch_press: <none>, \
             key_press: <none>, key_enter: <none>",
            serial_tracker.to_string_description()
        );
        queue.fast_forward_by(TimeDelta::from_millis(1500));
        serial_tracker.update_serial(SerialType::KeyEnter, 7);
        assert_eq!(
            "mouse_enter: <none>, mouse_press: <none>, touch_press: <none>, \
             key_press: <none>, key_enter: tracker_id=7, time=1.5 s",
            serial_tracker.to_string_description()
        );
    }

    #[test]
    #[should_panic]
    fn empty_types_panic() {
        let clock: Rc<dyn Clock> = Rc::new(TaskQueue::default());
        let serial_tracker = SerialTracker::new(clock);
        let _ = serial_tracker.get_serial_of(&[]);
    }
}
