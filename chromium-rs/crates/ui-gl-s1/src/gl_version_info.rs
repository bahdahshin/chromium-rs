// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gl/gl_version_info.h` and `ui/gl/gl_version_info.cc`: the version,
//! vendor and driver of the GL implementation, parsed from the GL version and
//! renderer strings.
//!
//! Differences from the C++: `LOG(FATAL)` on a version string that does not
//! start with "OpenGL ES " returns an error from [`GlVersionInfo::new`]
//! instead of ending the process. The `DCHECK`s are not ported.

use chromium_base::strings::trim_ascii_whitespace;
use ui_gfx_s1::extension_set::ExtensionSet;

/// The version string does not start with "OpenGL ES ". C++ ends the process
/// on it. The caller decides what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidVersionStringError {
    /// The string that was given.
    pub version: String,
}

/// Versions and drivers of a GL implementation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlVersionInfo {
    pub is_angle: bool,
    pub is_d3d: bool,
    pub is_mesa: bool,
    pub is_swiftshader: bool,
    pub is_angle_metal: bool,
    pub is_angle_swiftshader: bool,
    pub is_angle_vulkan: bool,
    pub major_version: u32,
    pub minor_version: u32,
    pub is_es2: bool,
    pub is_es3: bool,
    pub driver_vendor: String,
    pub driver_version: String,
}

/// Version strings for GL and GLSL, as `glGetString` would give them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VersionStrings {
    pub gl_version: &'static str,
    pub glsl_version: &'static str,
}

/// The vendor that a key in the driver string names, if the key is known.
fn vendor_for_key(key: &str) -> Option<&'static str> {
    match key {
        "ANGLE" => Some("ANGLE"),
        "Mesa" => Some("Mesa"),
        "INTEL" => Some("INTEL"),
        "NVIDIA" => Some("NVIDIA"),
        "ATI" => Some("ATI"),
        "FireGL" => Some("FireGL"),
        "Chromium" => Some("Chromium"),
        "APPLE" => Some("APPLE"),
        "AMD" => Some("AMD"),
        "Metal" => Some("Apple"),
        _ => None,
    }
}

const ES_PREFIX: &str = "OpenGL ES ";

/// Splits `s` at any of the `" -()@"` characters, trims the pieces, and drops
/// the empty ones. This is `base::SplitStringPiece` with those options.
fn split_pieces(s: &str) -> Vec<&str> {
    s.split([' ', '-', '(', ')', '@'])
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// Splits `s` at `sep`, trims the pieces and drops the empty ones.
fn split_trimmed(s: &str, sep: char) -> Vec<&str> {
    s.split(sep)
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// `base::Version` for a string of dot-separated numbers. Returns `None` when
/// the string is not a valid version.
fn parse_version_components(s: &str) -> Option<Vec<u32>> {
    if s.is_empty() {
        return None;
    }
    s.split('.')
        .map(|part| {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                None
            } else {
                part.parse::<u32>().ok()
            }
        })
        .collect()
}

/// The pieces of a version string after the "OpenGL ES " prefix. The version
/// number is the first piece, and a trailing 'V' is removed from it: some
/// drivers write "3.1V@104.0".
fn version_pieces(after_prefix: &str) -> Vec<&str> {
    let mut pieces = split_pieces(after_prefix);
    if let Some(first) = pieces.first_mut() {
        if let Some(stripped) = first.strip_suffix('V') {
            *first = stripped;
        }
    }
    pieces
}

impl GlVersionInfo {
    /// Parses the version and renderer strings. `version_str` and
    /// `renderer_str` are null in C++ when they are absent, which is `None`.
    /// Returns an error when `version_str` is not an OpenGL ES version string.
    pub fn new(
        version_str: Option<&str>,
        renderer_str: Option<&str>,
        _extensions: &ExtensionSet<'_>,
    ) -> Result<Self, InvalidVersionStringError> {
        let mut info = Self::default();
        info.initialize(version_str, renderer_str)?;
        Ok(info)
    }

    fn initialize(
        &mut self,
        version_str: Option<&str>,
        renderer_str: Option<&str>,
    ) -> Result<(), InvalidVersionStringError> {
        if let Some(version) = version_str {
            self.parse_version_string(version)?;
            self.parse_driver_info(version);
        }
        // ANGLE's version string does not contain useful information for
        // GLVersionInfo. When parsing ANGLE, its renderer string is also parsed,
        // since it contains the driver's version string.
        if let Some(renderer) = renderer_str {
            self.is_angle = renderer.starts_with("ANGLE");
            self.is_mesa = renderer.starts_with("Mesa");
            if self.is_angle {
                self.is_angle_swiftshader = renderer.contains("SwiftShader Device");
                self.is_angle_vulkan = renderer.contains("Vulkan");
                self.is_angle_metal = renderer.contains("ANGLE Metal");
            }
            self.is_swiftshader = renderer.starts_with("Google SwiftShader");
            // An ANGLE renderer string contains "Direct3D9", "Direct3DEx", or
            // "Direct3D11" on D3D backends.
            self.is_d3d = renderer.contains("Direct3D");
            if self.is_angle && self.driver_vendor == "ANGLE" {
                self.extract_driver_vendor_angle(renderer);
            }
        }
        Ok(())
    }

    fn parse_version_string(&mut self, version_str: &str) -> Result<(), InvalidVersionStringError> {
        // Make sure the outputs are always initialized.
        self.major_version = 0;
        self.minor_version = 0;
        self.is_es2 = false;
        self.is_es3 = false;

        let Some(after_prefix) = version_str.strip_prefix(ES_PREFIX) else {
            return Err(InvalidVersionStringError {
                version: version_str.to_owned(),
            });
        };
        let pieces = version_pieces(after_prefix);
        // This should never happen, but tolerate bad driver behaviour.
        let Some(&first) = pieces.first() else {
            return Ok(());
        };
        if let Some(components) = parse_version_components(first) {
            if let Some(&major) = components.first() {
                self.major_version = major;
            }
            if let Some(&minor) = components.get(1) {
                self.minor_version = minor;
            }
            if self.major_version == 2 {
                self.is_es2 = true;
            }
            if self.major_version == 3 {
                self.is_es3 = true;
            }
        }
        Ok(())
    }

    fn parse_driver_info(&mut self, version_str: &str) {
        let lstr = version_str.strip_prefix(ES_PREFIX).unwrap_or(version_str);
        let pieces = version_pieces(lstr);
        // This should never happen, but tolerate bad driver behaviour.
        if pieces.len() <= 1 {
            return;
        }

        // Map key strings to driver vendors. The key is followed by the driver
        // version.
        for (ii, piece) in pieces.iter().enumerate().skip(1) {
            if let Some(vendor) = vendor_for_key(piece) {
                self.driver_vendor = vendor.to_owned();
                if let Some(&version) = pieces.get(ii + 1) {
                    self.driver_version = version.to_owned();
                }
                return;
            }
        }

        if pieces.len() == 2 {
            let mut version = pieces.get(1).copied().unwrap_or_default();
            if let Some(stripped) = version.strip_prefix('V') {
                version = stripped;
            }
            self.driver_version = version.to_owned();
            return;
        }

        // Mali drivers: v1.r12p0-04rel0.44f2946824bb8739781564bffe2110c9
        let mali_piece = pieces.get(1).copied().unwrap_or_default();
        if let Some(rest) = mali_piece.strip_prefix("v1.r") {
            let numbers = split_trimmed(rest, 'p');
            if numbers.len() != 2 {
                return;
            }
            let parts = split_trimmed(pieces.get(2).copied().unwrap_or_default(), '.');
            if parts.len() != 2 {
                return;
            }
            let (Some(&major), Some(&minor), Some(&patch)) =
                (numbers.first(), numbers.get(1), parts.first())
            else {
                return;
            };
            self.driver_vendor = "ARM".to_owned();
            self.driver_version = format!("{major}.{minor}.{patch}");
            return;
        }

        for piece in pieces.iter().skip(1) {
            if piece.contains('.') {
                self.driver_version = (*piece).to_owned();
                return;
            }
        }
    }

    fn extract_driver_vendor_angle(&mut self, renderer_str: &str) {
        // The renderer string has the format "ANGLE (GL_VENDOR, GL_RENDERER,
        // GL_VERSION)": the 7 bytes of "ANGLE (" and the last byte are removed.
        // C++ does the same for any string of 8 bytes or more. Shorter strings
        // are left empty here, where C++ would read out of range.
        let len = renderer_str.len();
        let mut rstr = if len >= 8 {
            renderer_str.get(7..len - 1).unwrap_or_default()
        } else {
            ""
        };

        let gl_strings = split_trimmed(rstr, ',');

        // The third part contains the native driver's version string. It
        // overrides anything parsed from ANGLE's GL_VERSION string.
        if gl_strings.len() >= 3 {
            // The first part contains the native driver's vendor string.
            if let Some(&vendor) = gl_strings.first() {
                self.driver_vendor = vendor.to_owned();
            }
            let native_version = gl_strings
                .get(2)
                .copied()
                .unwrap_or_default()
                .trim_matches(')')
                .to_owned();
            self.parse_driver_info(&native_version);
            return;
        }

        if rstr.starts_with("Vulkan ") {
            if let Some(pos) = rstr.find('(') {
                // C++ takes `size - 2` bytes from `pos + 1`, which runs to the end.
                let start = pos + 1;
                let end = (start + rstr.len().saturating_sub(2)).min(rstr.len());
                rstr = rstr.get(start..end).unwrap_or_default();
            }
        }
        if self.is_angle_swiftshader {
            self.driver_vendor = "ANGLE (Google)".to_owned();
        }
        if rstr.starts_with("NVIDIA ") {
            self.driver_vendor = "ANGLE (NVIDIA)".to_owned();
        } else if rstr.starts_with("Radeon ") {
            self.driver_vendor = "ANGLE (AMD)".to_owned();
        } else if rstr.starts_with("Intel") {
            for piece in split_trimmed(rstr, ',') {
                if piece.starts_with("Intel(R) ") {
                    self.driver_vendor = "ANGLE (Intel)".to_owned();
                    break;
                }
            }
        }
    }

    /// Returns `true` if the GLES version is at least `major.minor`.
    pub fn is_at_least_gles(&self, major: u32, minor: u32) -> bool {
        self.major_version > major || (self.major_version == major && self.minor_version >= minor)
    }

    /// Returns version strings for GL and GLSL, similar to `glGetString` with
    /// `GL_VERSION` and `GL_SHADING_LANGUAGE_VERSION` for the given major
    /// version. For other major versions C++ does not return a value. The
    /// strings are empty here.
    pub fn get_fake_version_strings(&self, major: u32, _minor: u32) -> VersionStrings {
        match major {
            2 => VersionStrings {
                gl_version: "OpenGL ES 2.0",
                glsl_version: "OpenGL ES GLSL ES 1.00",
            },
            3 => VersionStrings {
                gl_version: "OpenGL ES 3.0",
                glsl_version: "OpenGL ES GLSL ES 3.00",
            },
            _ => VersionStrings::default(),
        }
    }

    /// Returns `true` when the luminance and alpha texture formats must be
    /// emulated. ANGLE and SwiftShader do not need it.
    pub fn needs_luminance_alpha_emulation(&self) -> bool {
        !self.is_angle && !self.is_swiftshader && self.is_es3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_gl_version_string() {
        struct TestData {
            gl_version: &'static str,
            expected_gl_major: u32,
            expected_gl_minor: u32,
            expected_is_es2: bool,
            expected_is_es3: bool,
            expected_driver_vendor: &'static str,
            expected_driver_version: &'static str,
        }
        let test_data = [
            TestData {
                gl_version: "OpenGL ES 3.0",
                expected_gl_major: 3,
                expected_gl_minor: 0,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "",
                expected_driver_version: "",
            },
            TestData {
                gl_version: "OpenGL ES 3.2 v1.r12p0-04rel0.44f2946824bb8739781564bffe2110c9",
                expected_gl_major: 3,
                expected_gl_minor: 2,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "ARM",
                expected_driver_version: "12.0.04rel0",
            },
            TestData {
                gl_version: "OpenGL ES 3.0 V@84.0 AU@05.00.00.046.002 (CL@)",
                expected_gl_major: 3,
                expected_gl_minor: 0,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "",
                expected_driver_version: "84.0",
            },
            TestData {
                gl_version: "OpenGL ES 2.0 build 1.12@2701748",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_driver_vendor: "",
                expected_driver_version: "1.12",
            },
            TestData {
                gl_version: "OpenGL ES 3.1 V6.2.4.138003",
                expected_gl_major: 3,
                expected_gl_minor: 1,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "",
                expected_driver_version: "6.2.4.138003",
            },
            TestData {
                gl_version: "OpenGL ES 3.0 Mesa 12.0.3 (git-8b8f097)",
                expected_gl_major: 3,
                expected_gl_minor: 0,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "Mesa",
                expected_driver_version: "12.0.3",
            },
            TestData {
                gl_version: "OpenGL ES 3.0 SwiftShader 4.1.0.7",
                expected_gl_major: 3,
                expected_gl_minor: 0,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "",
                expected_driver_version: "4.1.0.7",
            },
            // This is a non spec compliant string from Nexus6 on Android N.
            TestData {
                gl_version: "OpenGL ES 3.1V@104.0",
                expected_gl_major: 3,
                expected_gl_minor: 1,
                expected_is_es2: false,
                expected_is_es3: true,
                expected_driver_vendor: "",
                expected_driver_version: "104.0",
            },
        ];
        let extensions = ExtensionSet::new();
        for test_case in &test_data {
            let version_info = GlVersionInfo::new(Some(test_case.gl_version), None, &extensions)
                .expect("the version string starts with OpenGL ES");
            assert_eq!(test_case.expected_gl_major, version_info.major_version);
            assert_eq!(test_case.expected_gl_minor, version_info.minor_version);
            assert_eq!(test_case.expected_is_es2, version_info.is_es2);
            assert_eq!(test_case.expected_is_es3, version_info.is_es3);
            assert_eq!(test_case.expected_driver_vendor, version_info.driver_vendor);
            assert_eq!(
                test_case.expected_driver_version,
                version_info.driver_version
            );
        }
    }

    #[test]
    fn driver_vendor_for_angle() {
        struct TestData {
            gl_version: &'static str,
            gl_renderer: &'static str,
            expected_gl_major: u32,
            expected_gl_minor: u32,
            expected_is_es2: bool,
            expected_is_es3: bool,
            expected_is_d3d: bool,
            expected_driver_vendor: &'static str,
            expected_driver_version: &'static str,
        }
        const ANGLE_VERSION: &str = "OpenGL ES 2.0.0 (ANGLE 2.1.4875 git hash: 32e78475b1c0)";
        let test_data = [
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (Intel Inc., Intel(R) UHD Graphics 630, OpenGL 4.1 INTEL-14.7.11)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "INTEL",
                expected_driver_version: "14.7.11",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (ATI Technologies Inc., AMD Radeon Pro 560X OpenGL Engine, OpenGL 4.1 ATI-3.10.19)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "ATI",
                expected_driver_version: "3.10.19",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (AMD, Metal Renderer: AMD Radeon Pro 560X, Version 10.15.7 (Build 19H114))",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "AMD",
                expected_driver_version: "10.15.7",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (Mesa/X.org, llvmpipe (LLVM 11.0.0 256 bits), OpenGL 4.5 (Core Profile) Mesa 20.2.4)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "Mesa",
                expected_driver_version: "20.2.4",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (Apple, Apple A12Z, OpenGL 4.1 Metal - 70.12.7)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "Apple",
                expected_driver_version: "70.12.7",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (NVIDIA Corporation, Quadro P1000/PCIe/SSE2, OpenGL 4.5.0 NVIDIA 440.100)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "NVIDIA",
                expected_driver_version: "440.100",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (NVIDIA, Vulkan 1.1.119 (NVIDIA Quadro P1000 (0x00001CB1)), NVIDIA-440.400.0)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "NVIDIA",
                expected_driver_version: "440.400.0",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (NVIDIA, NVIDIA Quadro P1000 Direct3D11 vs_5_0 ps_5_0, D3D11-23.21.13.9077)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: true,
                expected_driver_vendor: "NVIDIA",
                expected_driver_version: "23.21.13.9077",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (NVIDIA, NVIDIA Quadro P1000 Direct3D9Ex vs_3_0 ps_3_0, nvldumdx.dll-23.21.13.9077)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: true,
                expected_driver_vendor: "NVIDIA",
                expected_driver_version: "23.21.13.9077",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (NVIDIA Corporation, Quadro P1000/PCIe/SSE2, OpenGL 4.5.0 NVIDIA 390.77)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "NVIDIA",
                expected_driver_version: "390.77",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (NVIDIA, Vulkan 1.0.65 (NVIDIA Quadro P1000 (0x00001CB1)), NVIDIA-390.308.0)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "NVIDIA",
                expected_driver_version: "390.308.0",
            },
            TestData {
                gl_version: ANGLE_VERSION,
                gl_renderer: "ANGLE (Google, Vulkan 1.1.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver-5.0.0)",
                expected_gl_major: 2,
                expected_gl_minor: 0,
                expected_is_es2: true,
                expected_is_es3: false,
                expected_is_d3d: false,
                expected_driver_vendor: "Google",
                expected_driver_version: "5.0.0",
            },
        ];
        let extensions = ExtensionSet::new();
        for test_case in &test_data {
            let version_info = GlVersionInfo::new(
                Some(test_case.gl_version),
                Some(test_case.gl_renderer),
                &extensions,
            )
            .expect("the version string starts with OpenGL ES");
            assert!(version_info.is_angle);
            assert_eq!(test_case.expected_gl_major, version_info.major_version);
            assert_eq!(test_case.expected_gl_minor, version_info.minor_version);
            assert_eq!(test_case.expected_is_es2, version_info.is_es2);
            assert_eq!(test_case.expected_is_es3, version_info.is_es3);
            assert_eq!(test_case.expected_is_d3d, version_info.is_d3d);
            assert_eq!(test_case.expected_driver_vendor, version_info.driver_vendor);
            assert_eq!(
                test_case.expected_driver_version,
                version_info.driver_version
            );
        }
    }

    #[test]
    fn invalid_version_string_is_an_error() {
        let extensions = ExtensionSet::new();
        let result = GlVersionInfo::new(Some("OpenGL 4.5"), None, &extensions);
        assert_eq!(
            result,
            Err(InvalidVersionStringError {
                version: "OpenGL 4.5".to_owned()
            })
        );
    }

    #[test]
    fn fake_version_strings() {
        let info = GlVersionInfo::default();
        assert_eq!(
            info.get_fake_version_strings(2, 0).gl_version,
            "OpenGL ES 2.0"
        );
        assert_eq!(
            info.get_fake_version_strings(3, 0).glsl_version,
            "OpenGL ES GLSL ES 3.00"
        );
    }
}
