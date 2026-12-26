// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/nup_parameters.h` and `printing/nup_parameters.cc`.

/// `printing::NupParameters`: the layout of an N-up document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NupParameters {
    /// Orientation of the to-be-generated N-up PDF document.
    landscape: bool,
    num_pages_on_x_axis: i32,
    num_pages_on_y_axis: i32,
}

impl NupParameters {
    /// Callers should check `pages_per_sheet` with `is_supported` first, and
    /// only pass in supported values.
    pub fn new(pages_per_sheet: i32, is_source_landscape: bool) -> Self {
        let mut params = Self {
            landscape: false,
            num_pages_on_x_axis: 1,
            num_pages_on_y_axis: 1,
        };
        params.set_parameters(pages_per_sheet, is_source_landscape);
        params
    }

    /// Whether or not the input `pages_per_sheet` is a supported N-up value.
    /// Supported values are: 1 2 4 6 9 16.
    pub fn is_supported(pages_per_sheet: i32) -> bool {
        // Supports N-up: 1 2 4 6 9 16
        matches!(pages_per_sheet, 1 | 2 | 4 | 6 | 9 | 16)
    }

    pub fn landscape(&self) -> bool {
        self.landscape
    }

    pub fn num_pages_on_x_axis(&self) -> i32 {
        self.num_pages_on_x_axis
    }

    pub fn num_pages_on_y_axis(&self) -> i32 {
        self.num_pages_on_y_axis
    }

    /// Calculates `num_pages_on_x_axis`, `num_pages_on_y_axis` and `landscape`
    /// based on the input. An unsupported value leaves the defaults in place,
    /// as the C++ does in release builds.
    fn set_parameters(&mut self, pages_per_sheet: i32, is_source_landscape: bool) {
        debug_assert!(Self::is_supported(pages_per_sheet));
        match pages_per_sheet {
            1 => {
                self.num_pages_on_x_axis = 1;
                self.num_pages_on_y_axis = 1;
            }
            2 => {
                if !is_source_landscape {
                    self.num_pages_on_x_axis = 2;
                    self.num_pages_on_y_axis = 1;
                    self.landscape = true;
                } else {
                    self.num_pages_on_x_axis = 1;
                    self.num_pages_on_y_axis = 2;
                }
            }
            6 => {
                if !is_source_landscape {
                    self.num_pages_on_x_axis = 3;
                    self.num_pages_on_y_axis = 2;
                    self.landscape = true;
                } else {
                    self.num_pages_on_x_axis = 2;
                    self.num_pages_on_y_axis = 3;
                }
            }
            4 | 9 | 16 => {
                // Exact square roots of the supported values.
                let side = (pages_per_sheet as f64).sqrt() as i32;
                self.num_pages_on_x_axis = side;
                self.num_pages_on_y_axis = side;
                if is_source_landscape {
                    self.landscape = true;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_nup_params() {
        // 1-up, source portrait.
        let p = NupParameters::new(1, false);
        assert!(!p.landscape());
        assert_eq!(1, p.num_pages_on_x_axis());
        assert_eq!(1, p.num_pages_on_y_axis());

        // 1-up, source landscape.
        let p = NupParameters::new(1, true);
        assert!(!p.landscape());
        assert_eq!(1, p.num_pages_on_x_axis());
        assert_eq!(1, p.num_pages_on_y_axis());

        // 2-up, source portrait.
        let p = NupParameters::new(2, false);
        assert!(p.landscape());
        assert_eq!(2, p.num_pages_on_x_axis());
        assert_eq!(1, p.num_pages_on_y_axis());

        // 2-up, source landscape.
        let p = NupParameters::new(2, true);
        assert!(!p.landscape());
        assert_eq!(1, p.num_pages_on_x_axis());
        assert_eq!(2, p.num_pages_on_y_axis());

        // 4-up, source portrait.
        let p = NupParameters::new(4, false);
        assert!(!p.landscape());
        assert_eq!(2, p.num_pages_on_x_axis());
        assert_eq!(2, p.num_pages_on_y_axis());

        // 4-up, source landscape.
        let p = NupParameters::new(4, true);
        assert!(p.landscape());
        assert_eq!(2, p.num_pages_on_x_axis());
        assert_eq!(2, p.num_pages_on_y_axis());

        // 6-up, source portrait.
        let p = NupParameters::new(6, false);
        assert!(p.landscape());
        assert_eq!(3, p.num_pages_on_x_axis());
        assert_eq!(2, p.num_pages_on_y_axis());

        // 6-up, source landscape.
        let p = NupParameters::new(6, true);
        assert!(!p.landscape());
        assert_eq!(2, p.num_pages_on_x_axis());
        assert_eq!(3, p.num_pages_on_y_axis());

        // 9-up, source portrait.
        let p = NupParameters::new(9, false);
        assert!(!p.landscape());
        assert_eq!(3, p.num_pages_on_x_axis());
        assert_eq!(3, p.num_pages_on_y_axis());

        // 9-up, source landscape.
        let p = NupParameters::new(9, true);
        assert!(p.landscape());
        assert_eq!(3, p.num_pages_on_x_axis());
        assert_eq!(3, p.num_pages_on_y_axis());

        // 16-up, source portrait.
        let p = NupParameters::new(16, false);
        assert!(!p.landscape());
        assert_eq!(4, p.num_pages_on_x_axis());
        assert_eq!(4, p.num_pages_on_y_axis());

        // 16-up, source landscape.
        let p = NupParameters::new(16, true);
        assert!(p.landscape());
        assert_eq!(4, p.num_pages_on_x_axis());
        assert_eq!(4, p.num_pages_on_y_axis());
    }

    #[test]
    fn is_supported_values() {
        for n in [1, 2, 4, 6, 9, 16] {
            assert!(NupParameters::is_supported(n));
        }
        for n in [0, 3, 5, 7, 8, 10, 17, -1] {
            assert!(!NupParameters::is_supported(n));
        }
    }
}
