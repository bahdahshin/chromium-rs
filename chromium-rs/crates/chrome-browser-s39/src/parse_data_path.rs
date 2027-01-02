// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/print_preview/parse_data_path.{h,cc}`.

use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use chromium_base::token::{Token, UnguessableToken};

/// `printing::PrintPreviewIdAndPageIndex`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintPreviewIdAndPageIndex {
    /// Print Preview UI ID.
    pub ui_id: UnguessableToken,
    /// Zero-based page index, or `COMPLETE_PREVIEW_DOCUMENT_INDEX` for a
    /// print-ready PDF.
    pub page_index: i32,
}

/// `printing::ParseDataPath`. The query part of `path` (from the first '?') is
/// left out of the file name check. A path that ends in `/test.pdf` gives a
/// fixed UI ID and page 0. A path that ends in `/print.pdf` must have exactly
/// three '/'-separated parts: a UI ID, a page index and the file name. Each
/// part is trimmed of ASCII whitespace.
pub fn parse_data_path(path: &str) -> Option<PrintPreviewIdAndPageIndex> {
    let file_path = path.split('?').next().unwrap_or(path);
    if file_path.ends_with("/test.pdf") {
        let ui_id = UnguessableToken::deserialize(0x1234_5678_9abc_def0, 0x0fed_cba9_8765_4321)?;
        return Some(PrintPreviewIdAndPageIndex {
            ui_id,
            page_index: 0,
        });
    }
    if !file_path.ends_with("/print.pdf") {
        return None;
    }
    let parts: Vec<&str> = path.split('/').map(trim_ascii_whitespace).collect();
    let [ui_id_text, page_index_text, _file_name] = parts.as_slice() else {
        return None;
    };
    // `UnguessableToken::DeserializeFromString`: zero is rejected.
    let token = Token::from_string(ui_id_text)?;
    let ui_id = UnguessableToken::deserialize(token.high, token.low)?;
    let page_index = string_to_int::<i32>(page_index_text)?;
    Some(PrintPreviewIdAndPageIndex { ui_id, page_index })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;

    /// `base::UnguessableToken::Create()`.
    fn random_token() -> UnguessableToken {
        UnguessableToken::create(&SystemRandom)
    }

    fn fixed_token() -> UnguessableToken {
        match UnguessableToken::deserialize(0x1234_5678_9abc_def0, 0x0fed_cba9_8765_4321) {
            Some(token) => token,
            None => panic!("the fixed token is not zero"),
        }
    }

    #[test]
    fn parse_data_path() {
        let token = random_token();
        let parsed = super::parse_data_path(&format!("{token}/4/print.pdf"));
        assert_eq!(
            parsed,
            Some(PrintPreviewIdAndPageIndex {
                ui_id: token,
                page_index: 4,
            })
        );
    }

    #[test]
    fn parse_data_path_test() {
        let parsed = super::parse_data_path("123456789abcdef00fedcba987654321/0/test.pdf");
        assert_eq!(
            parsed,
            Some(PrintPreviewIdAndPageIndex {
                ui_id: fixed_token(),
                page_index: 0,
            })
        );
    }

    #[test]
    fn parse_data_path_valid() {
        let token = random_token();
        assert!(super::parse_data_path(&format!("{token}/2/print.pdf")).is_some());
    }

    #[test]
    fn parse_data_path_invalid() {
        // Doesn't end in print.pdf.
        assert!(super::parse_data_path("pdf/browser_api.js").is_none());
        // Doesn't have both page index and UI ID.
        assert!(super::parse_data_path("1234567890abcdef1234567890abcdef/print.pdf").is_none());
        // Invalid UI ID (not hex).
        assert!(super::parse_data_path("z234567890abcdef1234567890abcdef/0/print.pdf").is_none());
        // Invalid UI ID (too short).
        assert!(super::parse_data_path("1234567890abcdef1234567890abcde/0/print.pdf").is_none());
        // Non-integer page index.
        let token = random_token();
        assert!(super::parse_data_path(&format!("{token}/foo/print.pdf")).is_none());
    }
}
