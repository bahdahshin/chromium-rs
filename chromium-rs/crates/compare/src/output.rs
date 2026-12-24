// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Description of a result as `name=value` lines. This must match the `Out`
//! class in `tools/cpp-compare/drivers/driver.h`.

use std::collections::BTreeSet;
use std::fmt::Write;

#[derive(Default)]
pub struct Out {
    text: String,
    accepted: bool,
}

impl Out {
    /// Writes one number or flag.
    pub fn f(&mut self, name: &str, value: impl Value) {
        self.text.push_str(name);
        self.text.push('=');
        value.write(&mut self.text);
        self.text.push('\n');
    }

    pub fn hex(&mut self, name: &str, bytes: impl AsRef<[u8]>) {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        self.text.push_str(name);
        self.text.push('=');
        for &byte in bytes.as_ref() {
            self.text.push(DIGITS[usize::from(byte >> 4)].into());
            self.text.push(DIGITS[usize::from(byte & 15)].into());
        }
        self.text.push('\n');
    }

    pub fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
    }

    /// Records that the input got past the first checks. This is counted in
    /// the report and is not part of the compared text.
    pub fn accept(&mut self) {
        self.accepted = true;
    }

    pub fn into_parts(self) -> (String, bool) {
        (self.text, self.accepted)
    }
}

pub trait Value {
    fn write(&self, out: &mut String);
}

macro_rules! integers {
    ($($kind:ty)*) => {
        $(impl Value for $kind {
            fn write(&self, out: &mut String) {
                // Writing to a String cannot fail.
                let _ = write!(out, "{self}");
            }
        })*
    };
}
integers!(u8 u16 u32 u64 usize i8 i16 i32 i64);

impl Value for bool {
    fn write(&self, out: &mut String) {
        out.push(if *self { '1' } else { '0' });
    }
}

/// Written as a bit pattern, so that the comparison is exact.
impl Value for f64 {
    fn write(&self, out: &mut String) {
        self.to_bits().write(out);
    }
}

impl<T: Value + ?Sized> Value for &T {
    fn write(&self, out: &mut String) {
        (**self).write(out);
    }
}

fn write_list(items: impl IntoIterator<Item = impl Value>, out: &mut String) {
    out.push('[');
    for item in items {
        item.write(out);
        out.push(',');
    }
    out.push(']');
}

impl<T: Value> Value for [T] {
    fn write(&self, out: &mut String) {
        write_list(self, out);
    }
}

impl<T: Value, const N: usize> Value for [T; N] {
    fn write(&self, out: &mut String) {
        write_list(self, out);
    }
}

impl<T: Value> Value for BTreeSet<T> {
    fn write(&self, out: &mut String) {
        write_list(self, out);
    }
}

/// Writes fields of a struct under their own names.
#[macro_export]
macro_rules! fields {
    ($out:expr, $from:expr, $($name:ident)*) => {
        $($out.f(stringify!($name), $from.$name);)*
    };
}
