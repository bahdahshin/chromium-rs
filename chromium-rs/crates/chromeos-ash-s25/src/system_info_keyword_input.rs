// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/launcher_search/system_info/system_info_keyword_input.{h,cc}`.
//!
//! The keyword is UTF-16, as `std::u16string` is, so it is kept as `Vec<u16>`
//! and may hold unpaired surrogates. The C++ default constructor leaves the
//! input type uninitialized, so there is no `Default` here.

/// `launcher_search::SystemInfoInputType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemInfoInputType {
    Cpu,
    Version,
    Memory,
    Battery,
    Storage,
}

/// `launcher_search::SystemInfoKeywordInput`: a keyword of the launcher, and
/// the kind of system information that it asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemInfoKeywordInput {
    input_type: SystemInfoInputType,
    keyword: Vec<u16>,
}

impl SystemInfoKeywordInput {
    /// The constructor, which keeps the input type and the keyword.
    pub fn new(input_type: SystemInfoInputType, keyword: Vec<u16>) -> Self {
        Self {
            input_type,
            keyword,
        }
    }

    /// `GetInputType`.
    pub fn get_input_type(&self) -> SystemInfoInputType {
        self.input_type
    }

    /// `GetKeyword`: a copy of the keyword.
    pub fn get_keyword(&self) -> Vec<u16> {
        self.keyword.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_type_and_the_keyword() {
        let keyword: Vec<u16> = "cpu".encode_utf16().collect();
        let input = SystemInfoKeywordInput::new(SystemInfoInputType::Cpu, keyword.clone());
        assert_eq!(input.get_input_type(), SystemInfoInputType::Cpu);
        assert_eq!(input.get_keyword(), keyword);
    }

    #[test]
    fn keeps_an_unpaired_surrogate() {
        let keyword = vec![0xD800_u16, 0x0061];
        let input = SystemInfoKeywordInput::new(SystemInfoInputType::Storage, keyword.clone());
        assert_eq!(input.get_keyword(), keyword);
        assert_eq!(input.get_input_type(), SystemInfoInputType::Storage);
    }
}
