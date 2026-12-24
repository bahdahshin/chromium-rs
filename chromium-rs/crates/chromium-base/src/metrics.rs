// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Histogram samples, recorded so that tests can check them.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Stands in for the `UmaHistogram*` functions and for `HistogramTester`. Pass it
/// to the code that records. Record the value that C++ would record: 0 or 1 for
/// booleans, the numeric value for enums, milliseconds for times. Clones share
/// the same samples.
#[derive(Clone, Debug, Default)]
pub struct Histograms(Rc<RefCell<BTreeMap<String, Vec<i64>>>>);

impl Histograms {
    pub fn record(&self, name: &str, sample: i64) {
        self.0
            .borrow_mut()
            .entry(name.to_owned())
            .or_default()
            .push(sample);
    }
    pub fn samples(&self, name: &str) -> Vec<i64> {
        self.0.borrow().get(name).cloned().unwrap_or_default()
    }
    pub fn count(&self, name: &str, sample: i64) -> usize {
        self.samples(name).iter().filter(|&&s| s == sample).count()
    }
    pub fn total(&self, name: &str) -> usize {
        self.samples(name).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records() {
        let histograms = Histograms::default();
        histograms.clone().record("A", 1);
        histograms.record("A", 2);
        assert_eq!(1, histograms.count("A", 2));
        assert_eq!(2, histograms.total("A"));
        assert_eq!(0, histograms.total("B"));
    }
}
