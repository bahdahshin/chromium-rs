// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/foundations/form_forest_util_inl.h`.

/// `for_each_in_set_difference`: calls `fun` for each element of `r1` whose
/// projection is not the projection of any element of `r2`. The elements
/// need not be sorted. The search for each element of `r2` starts where the
/// last one was found, and wraps around, as in the C++.
///
/// At most `r1.len() * r2.len()` comparisons.
pub fn for_each_in_set_difference<'a, T, K, P, F>(r1: &'a [T], r2: &'a [T], proj: P, mut fun: F)
where
    K: PartialEq + 'a,
    P: Fn(&'a T) -> &'a K,
    F: FnMut(&'a K),
{
    let mut offset: usize = 0;

    // Searches for `x` in `r2`. Starts at `offset` and then wraps around.
    // Stores a found position (modulo `size`) in `offset` for the next call.
    let mut contains = |x: &K| -> bool {
        let size = r2.len();
        for num in 0..size {
            let index = (offset + num) % size;
            if x == proj(&r2[index]) {
                offset = index + 1;
                return true;
            }
        }
        false
    };

    for x1 in r1 {
        let x = proj(x1);
        if !contains(x) {
            fun(x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::for_each_in_set_difference;

    #[test]
    fn calls_fun_for_elements_missing_from_r2_in_order() {
        let r1 = [1, 2, 3, 4];
        let r2 = [4, 2, 6];
        let mut diff = Vec::new();
        for_each_in_set_difference(&r1, &r2, |x: &i32| x, |x| diff.push(*x));
        assert_eq!(diff, vec![1, 3]);
    }

    #[test]
    fn empty_r2_gives_all_of_r1() {
        let r1 = [5, 6];
        let r2: [i32; 0] = [];
        let mut diff = Vec::new();
        for_each_in_set_difference(&r1, &r2, |x: &i32| x, |x| diff.push(*x));
        assert_eq!(diff, vec![5, 6]);
    }

    #[test]
    fn nothing_missing_when_r1_is_contained() {
        let r1 = [3, 1, 2];
        let r2 = [1, 2, 3];
        let mut calls = 0;
        for_each_in_set_difference(&r1, &r2, |x: &i32| x, |_| calls += 1);
        assert_eq!(calls, 0);
    }
}
