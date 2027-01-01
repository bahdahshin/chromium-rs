// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ozone/evdev/heatmap_palm_detector.h` and `.cc`: the interface of
//! the touch screen palm detector, and the registration of the live detector.
//!
//! The C++ base class registers itself in its constructor. In Rust the owner
//! creates a [`HeatmapPalmDetectorRegistration`] for its detector, which holds
//! only a weak handle, so the detector is still owned by the `Rc` of its owner.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::thread;

use chromium_base::time::Time;

/// Set to true to enable heatmap palm detection for local testing.
pub const HEATMAP_PALM_DETECTION: bool = false;

/// `HeatmapPalmDetector::ModelId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelId {
    NotSupported = 0,
    Rex = 1,
    Geralt = 2,
}

/// `HeatmapPalmDetector::CropHeatmap`: cropping by a number of rows and
/// columns from each direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CropHeatmap {
    pub bottom_crop: u16,
    pub left_crop: u16,
    pub right_crop: u16,
    pub top_crop: u16,
}

/// `HeatmapPalmDetector::TouchRecord`: the tracking ids of the touches at a
/// time. The timestamp matches a touch record to a palm detection result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchRecord {
    pub timestamp: Time,
    pub tracking_ids: Vec<i32>,
}

impl TouchRecord {
    pub fn new(timestamp: Time, tracking_ids: &[i32]) -> Self {
        Self {
            timestamp,
            tracking_ids: tracking_ids.to_vec(),
        }
    }
}

/// `ui::HeatmapPalmDetector`: the interface of a palm detector.
pub trait HeatmapPalmDetector {
    /// Starts the palm detection service for the model, the hidraw device path
    /// and an optional cropping of the heatmap.
    fn start(&mut self, model_id: ModelId, hidraw_path: &[u8], crop_heatmap: Option<CropHeatmap>);

    /// Whether the touch with `tracking_id` is detected as a palm.
    fn is_palm(&self, tracking_id: i32) -> bool;

    /// Whether the palm detection results are ready.
    fn is_ready(&self) -> bool;

    /// Adds a touch record. Its timestamp is used to match the palm detection
    /// results.
    fn add_touch_record(&mut self, timestamp: Time, tracking_ids: &[i32]);

    /// Removes the tracking id of a touch that is no longer on the screen.
    fn remove_touch(&mut self, tracking_id: i32);
}

/// The live detector of this thread, if any.
type Live = Weak<RefCell<dyn HeatmapPalmDetector>>;

thread_local! {
    static INSTANCE: RefCell<Option<Live>> = const { RefCell::new(None) };
}

/// Makes a detector the live one while it exists. At most one may exist.
pub struct HeatmapPalmDetectorRegistration {
    detector: Live,
}

impl HeatmapPalmDetectorRegistration {
    /// `HeatmapPalmDetector::HeatmapPalmDetector()`.
    ///
    /// # Panics
    ///
    /// If another detector is live. This is the `CHECK(!g_instance)` of the
    /// C++ code.
    pub fn new(detector: &Rc<RefCell<dyn HeatmapPalmDetector>>) -> Self {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let live = slot.as_ref().is_some_and(|live| live.strong_count() > 0);
            assert!(!live, "a HeatmapPalmDetector already exists");
            *slot = Some(Rc::downgrade(detector));
        });
        Self {
            detector: Rc::downgrade(detector),
        }
    }
}

impl Drop for HeatmapPalmDetectorRegistration {
    /// `HeatmapPalmDetector::~HeatmapPalmDetector()`.
    ///
    /// # Panics
    ///
    /// If the live detector is not this one. This is the `CHECK_EQ` of the C++
    /// code.
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let is_this = slot
                .as_ref()
                .is_some_and(|live| Weak::ptr_eq(live, &self.detector));
            // A second panic during an unwind aborts the process, so the check
            // is left out then. The slot is cleared only for this detector, as
            // the C++ `g_instance = nullptr` runs after the CHECK_EQ.
            if !thread::panicking() {
                assert!(is_this, "the live HeatmapPalmDetector is another one");
            }
            if is_this {
                *slot = None;
            }
        });
    }
}

/// `HeatmapPalmDetector::GetInstance()`: the live detector of this thread.
pub fn get_instance() -> Option<Rc<RefCell<dyn HeatmapPalmDetector>>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        records: Vec<i32>,
    }

    impl HeatmapPalmDetector for Fake {
        fn start(&mut self, _: ModelId, _: &[u8], _: Option<CropHeatmap>) {}
        fn is_palm(&self, tracking_id: i32) -> bool {
            self.records.contains(&tracking_id)
        }
        fn is_ready(&self) -> bool {
            true
        }
        fn add_touch_record(&mut self, _timestamp: Time, tracking_ids: &[i32]) {
            self.records.extend_from_slice(tracking_ids);
        }
        fn remove_touch(&mut self, tracking_id: i32) {
            self.records.retain(|&id| id != tracking_id);
        }
    }

    #[test]
    fn registration_makes_the_detector_live() {
        assert!(get_instance().is_none());
        let detector: Rc<RefCell<dyn HeatmapPalmDetector>> = Rc::new(RefCell::new(Fake::default()));
        {
            let _registration = HeatmapPalmDetectorRegistration::new(&detector);
            let live = get_instance().expect("a live detector");
            live.borrow_mut().add_touch_record(Time::default(), &[3]);
            assert!(live.borrow().is_palm(3));
            assert!(!live.borrow().is_palm(4));
        }
        assert!(get_instance().is_none());
    }

    #[test]
    fn touch_record_copies_the_ids() {
        let record = TouchRecord::new(Time::default(), &[1, 2]);
        assert_eq!(record.tracking_ids, vec![1, 2]);
        const { assert!(!HEATMAP_PALM_DETECTION) };
    }
}
