// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visited_url_ranking/public/decoration.h` and `.cc`.

/// `visited_url_ranking::DecorationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DecorationType {
    #[default]
    Unknown = 0,
    VisitedXAgo = 1,
    MostRecent = 2,
    FrequentlyVisited = 3,
    FrequentlyVisitedAtTime = 4,
}

/// `visited_url_ranking::Decoration`: a type and a display string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decoration {
    decoration_type: DecorationType,
    display_string: Vec<u16>,
}

impl Decoration {
    /// `Decoration::Decoration(DecorationType, std::u16string)`.
    pub fn new(decoration_type: DecorationType, display_string: Vec<u16>) -> Self {
        Self {
            decoration_type,
            display_string,
        }
    }

    /// `Decoration::GetType`.
    pub fn get_type(&self) -> DecorationType {
        self.decoration_type
    }

    /// `Decoration::GetDisplayString`. The text is UTF-16, as in the C++.
    pub fn get_display_string(&self) -> Vec<u16> {
        self.display_string.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_type_and_string() {
        let text: Vec<u16> = "Visited 2 days ago".encode_utf16().collect();
        let decoration = Decoration::new(DecorationType::VisitedXAgo, text.clone());
        assert_eq!(decoration.get_type(), DecorationType::VisitedXAgo);
        assert_eq!(decoration.get_display_string(), text);
    }

    #[test]
    fn copy_keeps_values() {
        let decoration = Decoration::new(DecorationType::MostRecent, vec![0x41]);
        let copy = decoration.clone();
        assert_eq!(copy.get_type(), DecorationType::MostRecent);
        assert_eq!(copy.get_display_string(), vec![0x41]);
    }

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(DecorationType::Unknown as i32, 0);
        assert_eq!(DecorationType::VisitedXAgo as i32, 1);
        assert_eq!(DecorationType::MostRecent as i32, 2);
        assert_eq!(DecorationType::FrequentlyVisited as i32, 3);
        assert_eq!(DecorationType::FrequentlyVisitedAtTime as i32, 4);
    }
}
