// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/paint/skottie_text_property_value.{h,cc}`.

use cc_raster_s1::skottie_resource_metadata::SkottieResourceIdHash;
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use ui_gfx_s2::geometry::RectF;

/// The fields of a Skottie text property that a caller may override: the text
/// and the box. Other fields keep the values baked into the Lottie file.
///
/// The text is reference-counted, so copies are cheap. Its hash is kept for
/// the comparison operator, as in C++, where `base::FastHash` is used. Here
/// the hash comes from `DefaultHasher`, which gives the same behaviour within
/// a process.
#[derive(Clone, Debug)]
pub struct SkottieTextPropertyValue {
    text: Rc<String>,
    // For the fast comparison operator.
    text_hash: u64,
    box_: RectF,
}

fn text_hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl SkottieTextPropertyValue {
    pub fn new(text: String, box_: RectF) -> Self {
        let text_hash = text_hash_of(&text);
        Self {
            text: Rc::new(text),
            text_hash,
            box_,
        }
    }

    /// `SetText`: an unchanged hash keeps the old text, as in C++.
    pub fn set_text(&mut self, text: String) {
        let incoming_text_hash = text_hash_of(&text);
        if incoming_text_hash == self.text_hash {
            return;
        }
        self.text_hash = incoming_text_hash;
        self.text = Rc::new(text);
    }

    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    pub fn set_box(&mut self, box_: RectF) {
        self.box_ = box_;
    }

    pub fn box_(&self) -> &RectF {
        &self.box_
    }
}

impl PartialEq for SkottieTextPropertyValue {
    fn eq(&self, other: &Self) -> bool {
        self.text_hash == other.text_hash && self.box_ == other.box_
    }
}

/// Node name in the Lottie file (hashed) to the corresponding
/// [`SkottieTextPropertyValue`]. `base::flat_map` is sorted, as a `BTreeMap`
/// is.
pub type SkottieTextPropertyValueMap = BTreeMap<SkottieResourceIdHash, SkottieTextPropertyValue>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_text() {
        let mut val = SkottieTextPropertyValue::new("test-1".to_string(), RectF::default());
        assert_eq!("test-1", val.text());
        val.set_text("test-2".to_string());
        assert_eq!("test-2", val.text());
    }

    #[test]
    fn comparison_operator() {
        let rect = RectF::from_xywh(10.0, 20.0, 100.0, 200.0);
        let val = SkottieTextPropertyValue::new("test-1".to_string(), rect);
        let val_2 = SkottieTextPropertyValue::new("test-1".to_string(), rect);
        assert!(val == val_2);
        let val_copy = val.clone();
        assert!(val_copy == val);
        {
            let mut tmp = val.clone();
            tmp.set_text("test-2".to_string());
            assert!(val != tmp);
        }
        {
            let mut tmp = val.clone();
            tmp.set_box(RectF::from_xywh(20.0, 10.0, 200.0, 100.0));
            assert!(val != tmp);
        }
    }

    #[test]
    fn map_is_keyed_by_the_hash() {
        let mut map = SkottieTextPropertyValueMap::new();
        let key = SkottieResourceIdHash::from_unsafe_value(7);
        map.insert(
            key,
            SkottieTextPropertyValue::new("a".to_string(), RectF::default()),
        );
        assert_eq!("a", map[&key].text());
    }
}
