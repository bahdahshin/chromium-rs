// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/top_chrome/webui_contents_warmup_level.h`
//! and `.cc`.

/// `WebUIContentsWarmupLevel`: how a top-chrome WebUI was warmed up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebUIContentsWarmupLevel {
    /// No render process is available. No pre-existing process, including
    /// spare renderers, can be used or reused for this WebUI.
    NoRenderer,
    /// Uses a spare render process for this WebUI.
    SpareRenderer,
    /// Uses a render process that already hosts other WebUIs prior to this WebUI.
    DedicatedRenderer,
    /// Uses a WebContents that is preloaded with a different WebUI and therefore
    /// requires redirection to this WebUI.
    RedirectedWebContents,
    /// Uses a WebContents that is preloaded with this WebUI but is never shown.
    PreloadedWebContents,
    /// Re-showing a WebContents that has already navigated to this WebUI.
    ReshowingWebContents,
}

/// `ToString(WebUIContentsWarmupLevel)`.
pub fn to_string(warmup_level: WebUIContentsWarmupLevel) -> &'static str {
    match warmup_level {
        WebUIContentsWarmupLevel::NoRenderer => "NoRenderer",
        WebUIContentsWarmupLevel::SpareRenderer => "SpareRenderer",
        WebUIContentsWarmupLevel::DedicatedRenderer => "DedicatedRenderer",
        WebUIContentsWarmupLevel::RedirectedWebContents => "RedirectedWebContents",
        WebUIContentsWarmupLevel::PreloadedWebContents => "PreloadedWebContents",
        WebUIContentsWarmupLevel::ReshowingWebContents => "ReshowingWebContents",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_names_every_level() {
        assert_eq!(
            to_string(WebUIContentsWarmupLevel::NoRenderer),
            "NoRenderer"
        );
        assert_eq!(
            to_string(WebUIContentsWarmupLevel::SpareRenderer),
            "SpareRenderer"
        );
        assert_eq!(
            to_string(WebUIContentsWarmupLevel::DedicatedRenderer),
            "DedicatedRenderer"
        );
        assert_eq!(
            to_string(WebUIContentsWarmupLevel::RedirectedWebContents),
            "RedirectedWebContents"
        );
        assert_eq!(
            to_string(WebUIContentsWarmupLevel::PreloadedWebContents),
            "PreloadedWebContents"
        );
        assert_eq!(
            to_string(WebUIContentsWarmupLevel::ReshowingWebContents),
            "ReshowingWebContents"
        );
    }
}
