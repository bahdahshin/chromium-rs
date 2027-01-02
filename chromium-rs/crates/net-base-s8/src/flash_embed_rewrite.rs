// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `FlashEmbedRewrite` from `chrome/renderer/media/flash_embed_rewrite.h` and
//! `flash_embed_rewrite.cc`.
//!
//! Each site has its own rewrite: YouTube, Dailymotion and Vimeo. The rewrite
//! returns an empty URL when the URL is not a Flash embed of the site.

use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// The Flash embed URL rewrites of `FlashEmbedRewrite`.
pub struct FlashEmbedRewrite;

impl FlashEmbedRewrite {
    /// `RewriteFlashEmbedURL`: the HTML5 URL for a Flash embed of YouTube,
    /// Dailymotion or Vimeo. Returns an empty URL for any other URL.
    pub fn rewrite_flash_embed_url(url: &GURL) -> GURL {
        debug_assert!(url.is_valid());
        if url.domain_is(b"youtube.com") || url.domain_is(b"youtube-nocookie.com") {
            return Self::rewrite_youtube_flash_embed_url(url);
        }
        if url.domain_is(b"dailymotion.com") {
            return Self::rewrite_dailymotion_flash_embed_url(url);
        }
        if url.domain_is(b"vimeo.com") {
            return Self::rewrite_vimeo_flash_embed_url(url);
        }
        GURL::default()
    }

    /// `RewriteYouTubeFlashEmbedURL`: `/v/VIDEO_ID` becomes `/embed/VIDEO_ID`.
    fn rewrite_youtube_flash_embed_url(url: &GURL) -> GURL {
        // YouTube URLs are of the form youtube.com/v/VIDEO_ID. Check that the
        // given URL has that form.
        if !url.get_path().starts_with(b"/v/") {
            return GURL::default();
        }
        let deps = Url::default();
        let mut url_bytes = url.spec().to_vec();

        // If the website uses an invalid YouTube URL, fix it. The first
        // parameter must start with "?", and each later parameter with "&". The
        // Flash player can correct such URLs, so the HTML5 page must accept them
        // too.
        let index = url_bytes.iter().position(|&b| b == b'&' || b == b'?');
        if let Some(index) = index.filter(|&i| url_bytes[i] == b'&') {
            // "?" should appear first, before all parameters.
            url_bytes[index] = b'?';
            // Replace every later "?" with "&".
            for byte in url_bytes.iter_mut().skip(index + 1) {
                if *byte == b'?' {
                    *byte = b'&';
                }
            }
        }

        let corrected_url = GURL::from_bytes(&deps, &url_bytes);

        // Change the path to use the YouTube HTML5 API. The path must still start
        // with "/v/" after the fixes above.
        let path = corrected_url.get_path();
        if !path.starts_with(b"/v/") {
            return GURL::default();
        }
        let mut new_path = b"/embed/".to_vec();
        new_path.extend_from_slice(path.get(3..).unwrap_or(&[]));

        let mut replacements = Replacements::<u8>::default();
        replacements.set_path_str(&new_path);
        corrected_url.replace_components(&deps, &replacements)
    }

    /// `RewriteDailymotionFlashEmbedURL`: `/swf/` and `/swf/video/` become
    /// `/embed/video/`.
    fn rewrite_dailymotion_flash_embed_url(url: &GURL) -> GURL {
        // Dailymotion Flash embeds are of the form /swf/ or /swf/video/.
        let path = url.get_path();
        if !path.starts_with(b"/swf/") {
            return GURL::default();
        }
        let replace_length = if path.starts_with(b"/swf/video/") {
            11
        } else {
            5
        };
        let mut new_path = b"/embed/video/".to_vec();
        new_path.extend_from_slice(path.get(replace_length..).unwrap_or(&[]));

        let deps = Url::default();
        let mut replacements = Replacements::<u8>::default();
        replacements.set_path_str(&new_path);
        url.replace_components(&deps, &replacements)
    }

    /// `RewriteVimeoFlashEmbedURL`: `/moogaloop.swf?clip_id=ID` becomes the
    /// player URL of the clip.
    fn rewrite_vimeo_flash_embed_url(url: &GURL) -> GURL {
        // Vimeo Flash embeds are of the form
        // http://vimeo.com/moogaloop.swf?clip_id=XXX
        if !url.path().starts_with(b"/moogaloop.swf") {
            return GURL::default();
        }
        let spec = url.spec();
        let Some(found) = find(spec, b"clip_id=", 0) else {
            return GURL::default();
        };
        let clip_id_start = found + 8;
        let clip_id_end = find(spec, b"&", clip_id_start).unwrap_or(spec.len());
        let clip_id = spec.get(clip_id_start..clip_id_end).unwrap_or(&[]);

        let mut new_url = url.scheme().to_vec();
        new_url.extend_from_slice(b"://player.vimeo.com/video/");
        new_url.extend_from_slice(clip_id);
        GURL::from_bytes(&Url::default(), &new_url)
    }
}

/// `std::string::find` of `needle` in `haystack`, from `start`.
fn find(haystack: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    let rest = haystack.get(start..)?;
    rest.windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| offset + start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// `EXPECT_EQ(GURL(expected), RewriteFlashEmbedURL(GURL(original)))`.
    fn check(original: &str, expected: &str) {
        let rewritten = FlashEmbedRewrite::rewrite_flash_embed_url(&gurl(original));
        let expected = gurl(expected);
        assert_eq!(rewritten.spec(), expected.spec(), "rewrite of {original}");
        assert_eq!(rewritten.is_valid(), expected.is_valid());
    }

    #[test]
    fn youtube_rewrite_embed() {
        let test_data = [
            // { original, expected }
            ("http://youtube.com", ""),
            ("http://www.youtube.com", ""),
            ("https://www.youtube.com", ""),
            ("http://www.foo.youtube.com", ""),
            ("https://www.foo.youtube.com", ""),
            // Non-YouTube domains shouldn't be modified
            ("http://www.plus.google.com", ""),
            // URL isn't using Flash
            ("http://www.youtube.com/embed/deadbeef", ""),
            // URL isn't using Flash, no www
            ("http://youtube.com/embed/deadbeef", ""),
            // URL isn't using Flash, invalid parameter construct
            ("http://www.youtube.com/embed/deadbeef&start=4", ""),
            // URL is using Flash, no www
            (
                "http://youtube.com/v/deadbeef",
                "http://youtube.com/embed/deadbeef",
            ),
            // URL is using Flash, is valid, https
            (
                "https://www.youtube.com/v/deadbeef",
                "https://www.youtube.com/embed/deadbeef",
            ),
            // URL is using Flash, is valid, http
            (
                "http://www.youtube.com/v/deadbeef",
                "http://www.youtube.com/embed/deadbeef",
            ),
            // URL is using Flash, valid
            (
                "https://www.foo.youtube.com/v/deadbeef",
                "https://www.foo.youtube.com/embed/deadbeef",
            ),
            // URL is using Flash, is valid, has one parameter
            (
                "http://www.youtube.com/v/deadbeef?start=4",
                "http://www.youtube.com/embed/deadbeef?start=4",
            ),
            // URL is using Flash, is valid, has multiple parameters
            (
                "http://www.youtube.com/v/deadbeef?start=4&fs=1",
                "http://www.youtube.com/embed/deadbeef?start=4&fs=1",
            ),
            // URL is using Flash, invalid parameter construct, has one parameter
            (
                "http://www.youtube.com/v/deadbeef&start=4",
                "http://www.youtube.com/embed/deadbeef?start=4",
            ),
            // URL is using Flash, invalid parameter construct, has multiple
            // parameters
            (
                "http://www.youtube.com/v/deadbeef&start=4&fs=1?foo=bar",
                "http://www.youtube.com/embed/deadbeef?start=4&fs=1&foo=bar",
            ),
            // URL is using Flash, invalid parameter construct, has multiple
            // parameters
            (
                "http://www.youtube.com/v/deadbeef&start=4&fs=1",
                "http://www.youtube.com/embed/deadbeef?start=4&fs=1",
            ),
            // Invalid parameter construct
            ("http://www.youtube.com/abcd/v/deadbeef", ""),
            // Invalid parameter construct
            (
                "http://www.youtube.com/v/abcd/",
                "http://www.youtube.com/embed/abcd/",
            ),
            // Invalid parameter construct
            (
                "http://www.youtube.com/v/123/",
                "http://www.youtube.com/embed/123/",
            ),
            // youtube-nocookie.com
            (
                "http://www.youtube-nocookie.com/v/123/",
                "http://www.youtube-nocookie.com/embed/123/",
            ),
            // youtube-nocookie.com, isn't using flash
            ("http://www.youtube-nocookie.com/embed/123/", ""),
            // youtube-nocookie.com, has one parameter
            (
                "http://www.youtube-nocookie.com/v/123?start=foo",
                "http://www.youtube-nocookie.com/embed/123?start=foo",
            ),
            // youtube-nocookie.com, has multiple parameters
            (
                "http://www.youtube-nocookie.com/v/123?start=foo&bar=baz",
                "http://www.youtube-nocookie.com/embed/123?start=foo&bar=baz",
            ),
            // youtube-nocookie.com, invalid parameter construct, has one parameter
            (
                "http://www.youtube-nocookie.com/v/123&start=foo",
                "http://www.youtube-nocookie.com/embed/123?start=foo",
            ),
            // youtube-nocookie.com, invalid parameter construct, has multiple
            // parameters
            (
                "http://www.youtube-nocookie.com/v/123&start=foo&bar=baz",
                "http://www.youtube-nocookie.com/embed/123?start=foo&bar=baz",
            ),
            // youtube-nocookie.com, https
            (
                "https://www.youtube-nocookie.com/v/123/",
                "https://www.youtube-nocookie.com/embed/123/",
            ),
            // URL isn't using Flash, has JS API enabled
            ("http://www.youtube.com/embed/deadbeef?enablejsapi=1", ""),
            // URL is using Flash, has JS API enabled
            (
                "http://www.youtube.com/v/deadbeef?enablejsapi=1",
                "http://www.youtube.com/embed/deadbeef?enablejsapi=1",
            ),
            // youtube-nocookie.com, has JS API enabled
            (
                "http://www.youtube-nocookie.com/v/123?enablejsapi=1",
                "http://www.youtube-nocookie.com/embed/123?enablejsapi=1",
            ),
            // ... with multiple parameters.
            (
                "http://www.youtube.com/v/deadbeef?enablejsapi=1&foo=2",
                "http://www.youtube.com/embed/deadbeef?enablejsapi=1&foo=2",
            ),
            // URL is using Flash, has JS API enabled, invalid parameter construct
            (
                "http://www.youtube.com/v/deadbeef&enablejsapi=1",
                "http://www.youtube.com/embed/deadbeef?enablejsapi=1",
            ),
            // ... with multiple parameters.
            (
                "http://www.youtube.com/v/deadbeef&enablejsapi=1&foo=2",
                "http://www.youtube.com/embed/deadbeef?enablejsapi=1&foo=2",
            ),
            // URL is using Flash, has JS API enabled, invalid parameter construct,
            // has multiple parameters
            (
                "http://www.youtube.com/v/deadbeef&start=4&enablejsapi=1",
                "http://www.youtube.com/embed/deadbeef?start=4&enablejsapi=1",
            ),
            // URL with a strange domain. crbug.com/40936143
            ("http://wrel=0&amp;coww.youtube.com/v/vxt_QAYSKLA", ""),
        ];
        for (original, expected) in test_data {
            check(original, expected);
        }
    }

    #[test]
    fn dailymotion_rewrite_embed() {
        let test_data = [
            // { original, expected }
            ("http://dailymotion.com", ""),
            ("http://www.dailymotion.com", ""),
            ("https://www.dailymotion.com", ""),
            ("http://www.foo.dailymotion.com", ""),
            ("https://www.foo.dailymotion.com", ""),
            // URL isn't using Flash
            ("http://www.dailymotion.com/embed/video/deadbeef", ""),
            // URL isn't using Flash, no www
            ("http://dailymotion.com/embed/video/deadbeef", ""),
            // URL isn't using Flash, invalid parameter construct
            (
                "http://www.dailymotion.com/embed/video/deadbeef&start=4",
                "",
            ),
            // URL is using Flash, no www
            (
                "http://dailymotion.com/swf/deadbeef",
                "http://dailymotion.com/embed/video/deadbeef",
            ),
            // URL is using Flash, is valid, https
            (
                "https://www.dailymotion.com/swf/deadbeef",
                "https://www.dailymotion.com/embed/video/deadbeef",
            ),
            // URL is using Flash, is valid, http
            (
                "http://www.dailymotion.com/swf/deadbeef",
                "http://www.dailymotion.com/embed/video/deadbeef",
            ),
            // URL is using Flash, valid
            (
                "https://www.foo.dailymotion.com/swf/deadbeef",
                "https://www.foo.dailymotion.com/embed/video/deadbeef",
            ),
            // URL is using Flash, is valid, has one parameter
            (
                "http://www.dailymotion.com/swf/deadbeef?start=4",
                "http://www.dailymotion.com/embed/video/deadbeef?start=4",
            ),
            // URL is using Flash, is valid, has multiple parameters
            (
                "http://www.dailymotion.com/swf/deadbeef?start=4&fs=1",
                "http://www.dailymotion.com/embed/video/deadbeef?start=4&fs=1",
            ),
            // URL is using Flash, invalid parameter construct, has one parameter
            (
                "http://www.dailymotion.com/swf/deadbeef&start=4",
                "http://www.dailymotion.com/embed/video/deadbeef&start=4",
            ),
            // Invalid URL.
            ("http://www.dailymotion.com/abcd/swf/deadbeef", ""),
            // Uses /swf/video/
            (
                "http://www.dailymotion.com/swf/video/deadbeef",
                "http://www.dailymotion.com/embed/video/deadbeef",
            ),
        ];
        for (original, expected) in test_data {
            check(original, expected);
        }
    }

    #[test]
    fn vimeo_rewrite_embed() {
        let test_data = [
            // { original, expected }
            ("http://vimeo.com", ""),
            ("http://wwwvimeo.com", ""),
            ("https://www.vimeo.com", ""),
            ("http://www.foo.vimeo.com", ""),
            ("https://www.foo.vimeo.com", ""),
            // URL isn't using Flash.
            ("https://player.vimeo.com/video/deadbeef", ""),
            // URL isn't using Flash, different origin.
            ("https://vimeo.com/video/deadbeef", ""),
            // URL is using Flash, is valid, http
            (
                "http://vimeo.com/moogaloop.swf?clip_id=deadbeef",
                "http://player.vimeo.com/video/deadbeef",
            ),
            // URL is using Flash, is valid, https
            (
                "https://vimeo.com/moogaloop.swf?clip_id=deadbeef",
                "https://player.vimeo.com/video/deadbeef",
            ),
            // URL is using Flash, is valid, has multiple parameters
            (
                "https://vimeo.com/moogaloop.swf?clip_id=deadbeef&amp;server=vimeo.com&amp;color=00adef&amp;fullscreen=1",
                "https://player.vimeo.com/video/deadbeef",
            ),
            // URL is using Flash, invalid parameter construct, has one parameter
            (
                "https://vimeo.com/moogaloop.swf&clip_id=deadbeef",
                "https://player.vimeo.com/video/deadbeef",
            ),
            // URL is using Flash, multiple parameters, clip_id in the middle
            (
                "https://vimeo.com/moogaloop.swf?server=vimeo.com&amp;clip_id=deadbeef&amp;color=00adef&amp;fullscreen=1",
                "https://player.vimeo.com/video/deadbeef",
            ),
            // URL is using Flash, multiple parameters, clip_id at the end
            (
                "https://vimeo.com/moogaloop.swf?server=vimeo.com&amp;color=00adef&amp;fullscreen=1?clip_id=deadbeef",
                "https://player.vimeo.com/video/deadbeef",
            ),
            // Invalid URL.
            ("https://vimeo.com/?clip_id=deadbeef", ""),
        ];
        for (original, expected) in test_data {
            check(original, expected);
        }
    }
}
