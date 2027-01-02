// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/util_win/av_products.h` and `.cc`.
//!
//! `GetAntiVirusProducts` lists the anti-virus products of the Windows Security
//! Center (WSC), and adds three that register nowhere else. The Windows calls
//! are the traits [`AvPlatform`], [`WscProductList`] and [`WscProduct`]. The
//! logic of the C++ is here: the result codes, the trimming of product names,
//! the hashes and the three detections.
//!
//! The hashes use `variations::HashName`, which needs SHA-1. The caller passes
//! it as [`ObsoletePrimitives`], as in `components-variations-s1`.
//!
//! Paths are text in this port, as the Windows APIs give them as UTF-16. An
//! invalid UTF-16 unit is replaced with U+FFFD.

use chromium_base::metrics::Histograms;
use chromium_base::strings::trim_ascii_whitespace;
use chromium_proto::third_party::metrics_proto::system_profile::{
    SystemProfileProto_AntiVirusProduct, SystemProfileProto_AntiVirusState,
};
use components_variations_s1::hashing::hash_name;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// `AvProduct`.
pub type AvProduct = SystemProfileProto_AntiVirusProduct;

/// The name of the histogram of the result code.
pub const RESULT_HISTOGRAM: &str = "UMA.AntiVirusMetricsProvider.Result";

/// `internal::ResultCode`. The values are the ones the histogram records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultCode {
    /// `kSuccess`.
    Success = 0,
    /// `kGenericFailure`.
    GenericFailure = 1,
    /// `kFailedToInitializeCOM`.
    FailedToInitializeCom = 2,
    /// `kFailedToCreateInstance`.
    FailedToCreateInstance = 3,
    /// `kFailedToInitializeProductList`.
    FailedToInitializeProductList = 4,
    /// `kFailedToGetProductCount`.
    FailedToGetProductCount = 5,
    /// `kFailedToGetItem`.
    FailedToGetItem = 6,
    /// `kFailedToGetProductState`.
    FailedToGetProductState = 7,
    /// `kProductStateInvalid`.
    ProductStateInvalid = 8,
    /// `kFailedToGetProductName`.
    FailedToGetProductName = 9,
    /// `kFailedToGetRemediationPath`.
    FailedToGetRemediationPath = 10,
    /// `kFailedToConnectToWMI`.
    FailedToConnectToWmi = 11,
    /// `kFailedToSetSecurityBlanket`.
    FailedToSetSecurityBlanket = 12,
    /// `kFailedToExecWMIQuery`.
    FailedToExecWmiQuery = 13,
    /// `kFailedToIterateResults`.
    FailedToIterateResults = 14,
    /// `kWSCNotAvailable`.
    WscNotAvailable = 15,
}

/// `internal::ResultCode::kMaxValue`.
pub const RESULT_CODE_MAX_VALUE: ResultCode = ResultCode::WscNotAvailable;

/// `IWSCProductList`.
pub trait WscProductList {
    /// `Initialize(WSC_SECURITY_PROVIDER_ANTIVIRUS)`: whether it succeeded.
    fn initialize_antivirus(&self) -> bool;
    /// `get_Count`. `None` if the call fails.
    fn count(&self) -> Option<i32>;
    /// `get_Item(index)`. `None` if the call fails.
    fn item(&self, index: i32) -> Option<Box<dyn WscProduct>>;
}

/// `IWscProduct`.
pub trait WscProduct {
    /// `get_ProductState`: the `WSC_SECURITY_PRODUCT_STATE` value. `None` if the
    /// call fails.
    fn product_state(&self) -> Option<i32>;
    /// `get_ProductName`, as the UTF-16 units of the BSTR. `None` if it fails.
    fn product_name(&self) -> Option<Vec<u16>>;
    /// `get_RemediationPath`, as the UTF-16 units of the BSTR. `None` if it
    /// fails.
    fn remediation_path(&self) -> Option<Vec<u16>>;
}

/// The Windows calls of this file.
pub trait AvPlatform {
    /// Whether the version of Windows is a server, where the Security Center
    /// APIs are not available.
    fn is_server_suite(&self) -> bool;

    /// `CoCreateInstance(WSCProductList)`. `None` if it fails.
    fn create_wsc_product_list(&self) -> Option<Box<dyn WscProductList>>;

    /// `DIR_PROGRAM_FILESX86`, or `None` if it is not known.
    fn program_files_x86(&self) -> Option<String>;

    /// `DIR_SYSTEM`, or `None` if it is not known.
    fn system_dir(&self) -> Option<String>;

    /// `DIR_PROGRAM_FILES6432`, or `None` if it is not known.
    fn program_files_6432(&self) -> Option<String>;

    /// `base::PathExists`.
    fn path_exists(&self, path: &str) -> bool;

    /// Whether this build is 64-bit (`defined(_WIN64)`).
    fn is_win64(&self) -> bool;

    /// `base::win::ExpandEnvironmentVariables`: `None` if it fails.
    fn expand_environment_variables(&self, path: &str) -> Option<String>;

    /// `FileVersionInfo::CreateFileVersionInfo(path)` and its product version.
    /// `None` if the file version information cannot be read.
    fn product_version(&self, full_path: &str) -> Option<String>;
}

/// `internal::ShouldFilterPart`. Filters any part of a product string that
/// looks like it might be a version number. Returns true if the part should be
/// removed from the product name.
fn should_filter_part(text: &str) -> bool {
    // Special case for "360" (used by Norton), "365" (used by Kaspersky) and
    // "NOD32" (used by ESET).
    if text == "365" || text == "360" || text == "NOD32" {
        return false;
    }
    text.bytes().any(|byte| byte.is_ascii_digit())
}

/// `internal::TrimVersionOfAvProductName`: removes the version numbers from the
/// parts after the first one of a product name.
pub fn trim_version_of_av_product_name(av_product: &str) -> String {
    // `base::SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_NONEMPTY`.
    let mut parts: Vec<&str> = av_product
        .split(' ')
        .map(trim_ascii_whitespace)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() >= 2 {
        // Skip the first part, and remove any that look like version numbers.
        let mut index = 0usize;
        parts.retain(|part| {
            index += 1;
            // The first part is kept.
            index == 1 || !should_filter_part(part)
        });
    }
    parts.join(" ")
}

/// `GetProductVersion`: reads the product version of the file at `path`, which
/// may have environment strings. `None` if it cannot be read.
fn get_product_version(platform: &dyn AvPlatform, path: &str) -> Option<String> {
    let mut path = path.to_string();
    let mut expanded_path = platform.expand_environment_variables(&path)?;
    if !platform.is_win64() && !platform.path_exists(&expanded_path) {
        // On 32-bit builds, the path might contain C:\Program Files (x86)
        // instead of C:\Program Files.
        path = path.replacen("%ProgramFiles%", "%ProgramW6432%", 1);
        expanded_path = platform.expand_environment_variables(&path)?;
    }
    // It is not an error if the product version cannot be read.
    platform.product_version(&expanded_path)
}

/// `FillAntiVirusProductsFromWSC`: the products of the Security Center. Returns
/// the result code of the first call that fails.
fn fill_anti_virus_products_from_wsc(
    platform: &dyn AvPlatform,
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
) -> Result<Vec<AvProduct>, ResultCode> {
    let product_list = platform
        .create_wsc_product_list()
        .ok_or(ResultCode::FailedToCreateInstance)?;
    if !product_list.initialize_antivirus() {
        return Err(ResultCode::FailedToInitializeProductList);
    }
    let product_count = product_list
        .count()
        .ok_or(ResultCode::FailedToGetProductCount)?;

    let mut result_list = Vec::new();
    for index in 0..product_count {
        let product = product_list
            .item(index)
            .ok_or(ResultCode::FailedToGetItem)?;

        let state = product
            .product_state()
            .ok_or(ResultCode::FailedToGetProductState)?;
        // The proto values of the states are the values of the API, as the
        // static asserts of the C++ check.
        let state = SystemProfileProto_AntiVirusState(state);
        if !matches!(state.0, 0..=3) {
            return Err(ResultCode::ProductStateInvalid);
        }

        let mut av_product = AvProduct {
            product_state: Some(state),
            ..Default::default()
        };

        let product_name = product
            .product_name()
            .ok_or(ResultCode::FailedToGetProductName)?;
        let name = trim_version_of_av_product_name(&String::from_utf16_lossy(&product_name));
        if report_full_names {
            av_product.product_name = Some(name.clone());
        }
        av_product.product_name_hash = Some(hash_name(primitives, &name));

        let remediation_path = product
            .remediation_path()
            .ok_or(ResultCode::FailedToGetRemediationPath)?;
        let path_str = String::from_utf16_lossy(&remediation_path);

        // Not a failure if the product version cannot be read from the file on
        // disk.
        if let Some(product_version) = get_product_version(platform, &path_str) {
            if report_full_names {
                av_product.product_version = Some(product_version.clone());
            }
            av_product.product_version_hash = Some(hash_name(primitives, &product_version));
        }

        result_list.push(av_product);
    }
    Ok(result_list)
}

/// Joins path components with the Windows separator, as `AppendASCII` does.
fn append_path(base: &str, components: &[&str]) -> String {
    let mut path = base.to_string();
    for component in components {
        if !path.ends_with('\\') {
            path.push('\\');
        }
        path.push_str(component);
    }
    path
}

/// Adds one product that is found by its file, and has the `STATE_ON` state,
/// as the three detections of the C++ do.
fn add_product(
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
    name: &str,
    product_version: &str,
    products: &mut Vec<AvProduct>,
) {
    let mut av_product = AvProduct {
        // Assume enabled, no easy way of knowing for sure.
        product_state: Some(SystemProfileProto_AntiVirusState::STATE_ON),
        ..Default::default()
    };
    if report_full_names {
        av_product.product_name = Some(name.to_string());
        av_product.product_version = Some(product_version.to_string());
    }
    av_product.product_name_hash = Some(hash_name(primitives, name));
    av_product.product_version_hash = Some(hash_name(primitives, product_version));
    products.push(av_product);
}

/// `MaybeAddTrusteerEndpointProtection`. Trusteer Rapport does not register
/// with WMI or Security Center, so this is a best effort detection.
fn maybe_add_trusteer_endpoint_protection(
    platform: &dyn AvPlatform,
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
    products: &mut Vec<AvProduct>,
) {
    // Rapport always installs into 32-bit Program Files.
    let Some(program_files) = platform.program_files_x86() else {
        return;
    };
    let binary_path = append_path(
        &program_files,
        &["Trusteer", "Rapport", "bin", "RapportService.exe"],
    );
    if !platform.path_exists(&binary_path) {
        return;
    }
    let Some(product_version) = get_product_version(platform, &binary_path) else {
        return;
    };
    // Taken from Add/Remove programs as the product name.
    add_product(
        report_full_names,
        primitives,
        "Trusteer Endpoint Protection",
        &product_version,
        products,
    );
}

/// `MaybeAddCarbonBlack`. Carbon Black does not register with WMI or Security
/// Center, so this looks for its driver in the Windows drivers directory.
fn maybe_add_carbon_black(
    platform: &dyn AvPlatform,
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
    products: &mut Vec<AvProduct>,
) {
    let Some(system_dir) = platform.system_dir() else {
        return;
    };
    let driver_path = append_path(&system_dir, &["drivers", "parity.sys"]);
    if !platform.path_exists(&driver_path) {
        return;
    }
    // This is the full version, including the patch level.
    let Some(product_version) = get_product_version(platform, &driver_path) else {
        return;
    };
    // This name is taken from the driver properties.
    add_product(
        report_full_names,
        primitives,
        "CB Protection",
        &product_version,
        products,
    );
}

/// `MaybeAddTopaz`. Topaz does not register with WMI or Security Center, so
/// this looks for its files. Its install directories are in the 64-bit Program
/// Files, and old versions are under `Diebold`.
fn maybe_add_topaz(
    platform: &dyn AvPlatform,
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
    products: &mut Vec<AvProduct>,
) {
    let Some(binary_path) = platform.program_files_6432() else {
        return;
    };
    for install_path in ["Topaz OFD", "Diebold"] {
        // Topaz ships with both 32-bit and 64-bit components. Check for just
        // one here.
        let dll_path = append_path(&binary_path, &[install_path, "Warsaw", "wslbdhm32.dll"]);
        if !platform.path_exists(&dll_path) {
            continue;
        }
        // This is the full version, including the patch level.
        let Some(product_version) = get_product_version(platform, &dll_path) else {
            continue;
        };
        // This name is taken from the properties of the installed files.
        add_product(
            report_full_names,
            primitives,
            "Topaz OFD",
            &product_version,
            products,
        );
        break;
    }
}

/// `MaybeAddUnregisteredAntiVirusProducts`.
fn maybe_add_unregistered_anti_virus_products(
    platform: &dyn AvPlatform,
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
    products: &mut Vec<AvProduct>,
) {
    maybe_add_trusteer_endpoint_protection(platform, report_full_names, primitives, products);
    maybe_add_carbon_black(platform, report_full_names, primitives, products);
    maybe_add_topaz(platform, report_full_names, primitives, products);
}

/// `GetAntiVirusProducts(report_full_names)`. Records the result code in
/// `RESULT_HISTOGRAM`.
///
/// The C++ asserts that the thread is in a single-threaded COM apartment. That
/// is a property of the thread of the platform, and is not checked here.
pub fn get_anti_virus_products(
    platform: &dyn AvPlatform,
    report_full_names: bool,
    primitives: &dyn ObsoletePrimitives,
    histograms: &Histograms,
) -> Vec<AvProduct> {
    let mut av_products = Vec::new();
    let result = if platform.is_server_suite() {
        // The Security Center APIs are not available on Server products.
        ResultCode::WscNotAvailable
    } else {
        match fill_anti_virus_products_from_wsc(platform, report_full_names, primitives) {
            Ok(products) => {
                av_products = products;
                ResultCode::Success
            }
            Err(code) => code,
        }
    };

    maybe_add_unregistered_anti_virus_products(
        platform,
        report_full_names,
        primitives,
        &mut av_products,
    );
    histograms.record(RESULT_HISTOGRAM, result as i64);
    av_products
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::metrics::Histograms;
    use crypto_s1::primitives::{HashState, HmacState};
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    /// Stands in for SHA-1 in these tests. The digest depends on the input, so
    /// the hashes can be compared with each other, but it is not SHA-1. The
    /// expected values of the C++ hashes are not checked here.
    struct WiringPrimitives;

    struct WiringHash {
        data: Vec<u8>,
    }

    impl HashState for WiringHash {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            let mut digest = vec![0u8; 20];
            for (i, byte) in self.data.iter().enumerate() {
                digest[i % 20] ^= byte.wrapping_add(i as u8);
            }
            digest
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(WiringHash {
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for WiringPrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(WiringHash { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            unimplemented_in_tests()
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            unimplemented_in_tests()
        }
    }

    /// The tests do not use MD5 or HMAC. This is never reached by them.
    fn unimplemented_in_tests<T>() -> T {
        panic!("MD5 and HMAC are not used by these tests")
    }

    /// A WSC product of the fake.
    #[derive(Clone)]
    struct FakeProduct {
        state: Option<i32>,
        name: Option<Vec<u16>>,
        path: Option<Vec<u16>>,
    }

    impl WscProduct for FakeProduct {
        fn product_state(&self) -> Option<i32> {
            self.state
        }
        fn product_name(&self) -> Option<Vec<u16>> {
            self.name.clone()
        }
        fn remediation_path(&self) -> Option<Vec<u16>> {
            self.path.clone()
        }
    }

    /// The product list of the fake. Each step can fail.
    #[derive(Clone, Default)]
    struct FakeList {
        initialize_ok: bool,
        count: Option<i32>,
        items: Vec<FakeProduct>,
        item_fails_at: Option<usize>,
    }

    impl WscProductList for FakeList {
        fn initialize_antivirus(&self) -> bool {
            self.initialize_ok
        }
        fn count(&self) -> Option<i32> {
            self.count
        }
        fn item(&self, index: i32) -> Option<Box<dyn WscProduct>> {
            if self.item_fails_at == Some(index as usize) {
                return None;
            }
            let product = self.items.get(index as usize)?.clone();
            Some(Box::new(product))
        }
    }

    /// The platform of the fake: the Security Center, the files and the
    /// directories.
    struct FakePlatform {
        server: bool,
        list: Option<FakeList>,
        files: BTreeMap<String, String>,
        expansions_fail: bool,
        win64: bool,
        dirs: BTreeMap<&'static str, &'static str>,
        existing: Vec<String>,
        expanded_calls: Rc<RefCell<Vec<String>>>,
    }

    impl FakePlatform {
        fn new() -> Self {
            Self {
                server: false,
                list: None,
                files: BTreeMap::new(),
                expansions_fail: false,
                win64: true,
                dirs: BTreeMap::new(),
                existing: Vec::new(),
                expanded_calls: Rc::default(),
            }
        }
    }

    impl AvPlatform for FakePlatform {
        fn is_server_suite(&self) -> bool {
            self.server
        }
        fn create_wsc_product_list(&self) -> Option<Box<dyn WscProductList>> {
            let list = self.list.clone()?;
            Some(Box::new(list))
        }
        fn program_files_x86(&self) -> Option<String> {
            self.dirs.get("program_files_x86").map(|s| s.to_string())
        }
        fn system_dir(&self) -> Option<String> {
            self.dirs.get("system").map(|s| s.to_string())
        }
        fn program_files_6432(&self) -> Option<String> {
            self.dirs.get("program_files_6432").map(|s| s.to_string())
        }
        fn path_exists(&self, path: &str) -> bool {
            self.existing.iter().any(|existing| existing == path)
        }
        fn is_win64(&self) -> bool {
            self.win64
        }
        fn expand_environment_variables(&self, path: &str) -> Option<String> {
            self.expanded_calls.borrow_mut().push(path.to_string());
            if self.expansions_fail {
                None
            } else {
                Some(path.to_string())
            }
        }
        fn product_version(&self, full_path: &str) -> Option<String> {
            self.files.get(full_path).cloned()
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn product(name: &str, path: &str, state: i32) -> FakeProduct {
        FakeProduct {
            state: Some(state),
            name: Some(wide(name)),
            path: Some(wide(path)),
        }
    }

    #[test]
    fn strip_product_version() {
        let testcases = [
            ("", ""),
            (" ", ""),
            ("1.0 AV 2.0", "1.0 AV"),
            ("Anti  Virus", "Anti Virus"),
            ("Windows Defender", "Windows Defender"),
            (
                "McAfee AntiVirus has a space at the end ",
                "McAfee AntiVirus has a space at the end",
            ),
            ("ESET NOD32 Antivirus 8.0", "ESET NOD32 Antivirus"),
            ("Norton 360", "Norton 360"),
            ("ESET Smart Security 9.0.381.1", "ESET Smart Security"),
            ("Trustwave AV 3_0_2547", "Trustwave AV"),
            (
                "nProtect Anti-Virus/Spyware V4.0",
                "nProtect Anti-Virus/Spyware",
            ),
            ("ESET NOD32 Antivirus 9.0.349.15P", "ESET NOD32 Antivirus"),
        ];
        for (input, output) in testcases {
            assert_eq!(
                trim_version_of_av_product_name(input),
                output,
                "input {input:?}"
            );
        }
    }

    #[test]
    fn filter_keeps_the_special_numbers() {
        assert!(!should_filter_part("365"));
        assert!(!should_filter_part("360"));
        assert!(!should_filter_part("NOD32"));
        assert!(should_filter_part("8.0"));
        assert!(should_filter_part("v2"));
        assert!(!should_filter_part("Antivirus"));
    }

    #[test]
    fn wsc_products_are_reported_with_their_state_and_hashes() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(1),
            items: vec![product("ESET NOD32 Antivirus 8.0", "C:\\eset.exe", 0)],
            item_fails_at: None,
        });
        platform
            .files
            .insert("C:\\eset.exe".to_string(), "8.0.1".to_string());
        let histograms = Histograms::default();
        let products = get_anti_virus_products(&platform, true, &WiringPrimitives, &histograms);

        assert_eq!(products.len(), 1);
        let av = &products[0];
        assert_eq!(
            av.product_state,
            Some(SystemProfileProto_AntiVirusState::STATE_ON)
        );
        assert_eq!(av.product_name.as_deref(), Some("ESET NOD32 Antivirus"));
        assert_eq!(av.product_version.as_deref(), Some("8.0.1"));
        assert_eq!(
            av.product_name_hash,
            Some(hash_name(&WiringPrimitives, "ESET NOD32 Antivirus"))
        );
        assert_eq!(
            av.product_version_hash,
            Some(hash_name(&WiringPrimitives, "8.0.1"))
        );
        assert_eq!(
            histograms.samples(RESULT_HISTOGRAM),
            vec![ResultCode::Success as i64]
        );
    }

    #[test]
    fn names_are_left_out_unless_full_names_are_asked_for() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(1),
            items: vec![product("Windows Defender", "C:\\x.exe", 1)],
            item_fails_at: None,
        });
        let products =
            get_anti_virus_products(&platform, false, &WiringPrimitives, &Histograms::default());
        assert_eq!(products[0].product_name, None);
        assert!(products[0].product_name_hash.is_some());
        // The file has no version, so none is hashed.
        assert_eq!(products[0].product_version_hash, None);
        assert_eq!(
            products[0].product_state,
            Some(SystemProfileProto_AntiVirusState::STATE_OFF)
        );
    }

    #[test]
    fn each_failing_step_gives_its_result_code() {
        let cases: Vec<(FakePlatform, ResultCode)> = vec![
            (FakePlatform::new(), ResultCode::FailedToCreateInstance),
            (
                {
                    let mut p = FakePlatform::new();
                    p.list = Some(FakeList::default());
                    p
                },
                ResultCode::FailedToInitializeProductList,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    p.list = Some(FakeList {
                        initialize_ok: true,
                        count: None,
                        ..Default::default()
                    });
                    p
                },
                ResultCode::FailedToGetProductCount,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    p.list = Some(FakeList {
                        initialize_ok: true,
                        count: Some(1),
                        items: vec![product("A", "p", 0)],
                        item_fails_at: Some(0),
                    });
                    p
                },
                ResultCode::FailedToGetItem,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    let mut bad = product("A", "p", 0);
                    bad.state = None;
                    p.list = Some(FakeList {
                        initialize_ok: true,
                        count: Some(1),
                        items: vec![bad],
                        item_fails_at: None,
                    });
                    p
                },
                ResultCode::FailedToGetProductState,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    p.list = Some(FakeList {
                        initialize_ok: true,
                        count: Some(1),
                        items: vec![product("A", "p", 4)],
                        item_fails_at: None,
                    });
                    p
                },
                ResultCode::ProductStateInvalid,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    let mut bad = product("A", "p", 0);
                    bad.name = None;
                    p.list = Some(FakeList {
                        initialize_ok: true,
                        count: Some(1),
                        items: vec![bad],
                        item_fails_at: None,
                    });
                    p
                },
                ResultCode::FailedToGetProductName,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    let mut bad = product("A", "p", 0);
                    bad.path = None;
                    p.list = Some(FakeList {
                        initialize_ok: true,
                        count: Some(1),
                        items: vec![bad],
                        item_fails_at: None,
                    });
                    p
                },
                ResultCode::FailedToGetRemediationPath,
            ),
            (
                {
                    let mut p = FakePlatform::new();
                    p.server = true;
                    p
                },
                ResultCode::WscNotAvailable,
            ),
        ];

        for (platform, expected) in cases {
            let histograms = Histograms::default();
            let products = get_anti_virus_products(&platform, true, &WiringPrimitives, &histograms);
            assert!(products.is_empty(), "{expected:?}");
            assert_eq!(histograms.samples(RESULT_HISTOGRAM), vec![expected as i64]);
        }
    }

    #[test]
    fn result_codes_have_the_values_of_the_histogram() {
        assert_eq!(ResultCode::Success as i64, 0);
        assert_eq!(ResultCode::GenericFailure as i64, 1);
        assert_eq!(ResultCode::ProductStateInvalid as i64, 8);
        assert_eq!(ResultCode::FailedToExecWmiQuery as i64, 13);
        assert_eq!(RESULT_CODE_MAX_VALUE as i64, 15);
    }

    #[test]
    fn a_product_whose_version_cannot_be_read_is_still_reported() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(1),
            items: vec![product("Vendor AV 2", "C:\\missing.exe", 0)],
            item_fails_at: None,
        });
        platform.expansions_fail = true;
        let products =
            get_anti_virus_products(&platform, true, &WiringPrimitives, &Histograms::default());
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].product_version, None);
        assert_eq!(products[0].product_name.as_deref(), Some("Vendor AV"));
    }

    #[test]
    fn trusteer_is_found_in_the_32_bit_program_files() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(0),
            ..Default::default()
        });
        platform
            .dirs
            .insert("program_files_x86", "C:\\Program Files (x86)");
        let binary = "C:\\Program Files (x86)\\Trusteer\\Rapport\\bin\\RapportService.exe";
        platform.existing.push(binary.to_string());
        platform.files.insert(binary.to_string(), "5.1".to_string());

        let products =
            get_anti_virus_products(&platform, true, &WiringPrimitives, &Histograms::default());
        assert_eq!(products.len(), 1);
        assert_eq!(
            products[0].product_name.as_deref(),
            Some("Trusteer Endpoint Protection")
        );
        assert_eq!(products[0].product_version.as_deref(), Some("5.1"));
        assert_eq!(
            products[0].product_state,
            Some(SystemProfileProto_AntiVirusState::STATE_ON)
        );
    }

    #[test]
    fn carbon_black_is_found_by_its_driver() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(0),
            ..Default::default()
        });
        platform.dirs.insert("system", "C:\\Windows\\system32");
        let driver = "C:\\Windows\\system32\\drivers\\parity.sys";
        platform.existing.push(driver.to_string());
        platform
            .files
            .insert(driver.to_string(), "3.2.1.4".to_string());

        let products =
            get_anti_virus_products(&platform, false, &WiringPrimitives, &Histograms::default());
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].product_name, None);
        assert_eq!(
            products[0].product_version_hash,
            Some(hash_name(&WiringPrimitives, "3.2.1.4"))
        );
    }

    #[test]
    fn topaz_uses_the_second_install_directory_when_the_first_is_missing() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(0),
            ..Default::default()
        });
        platform
            .dirs
            .insert("program_files_6432", "C:\\Program Files");
        let dll = "C:\\Program Files\\Diebold\\Warsaw\\wslbdhm32.dll";
        platform.existing.push(dll.to_string());
        platform.files.insert(dll.to_string(), "2.0".to_string());

        let products =
            get_anti_virus_products(&platform, true, &WiringPrimitives, &Histograms::default());
        assert_eq!(products.len(), 1);
        assert_eq!(products[0].product_name.as_deref(), Some("Topaz OFD"));
    }

    #[test]
    fn unregistered_products_follow_the_wsc_products_in_order() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(1),
            items: vec![product("Vendor AV", "C:\\v.exe", 0)],
            item_fails_at: None,
        });
        platform.dirs.insert("system", "C:\\Windows\\system32");
        platform
            .dirs
            .insert("program_files_6432", "C:\\Program Files");
        let driver = "C:\\Windows\\system32\\drivers\\parity.sys";
        platform.existing.push(driver.to_string());
        platform.files.insert(driver.to_string(), "1".to_string());

        let products =
            get_anti_virus_products(&platform, true, &WiringPrimitives, &Histograms::default());
        assert_eq!(products.len(), 2);
        assert_eq!(products[0].product_name.as_deref(), Some("Vendor AV"));
        assert_eq!(products[1].product_name.as_deref(), Some("CB Protection"));
    }

    #[test]
    fn a_32_bit_build_reads_the_program_files_path_of_64_bit_windows() {
        let mut platform = FakePlatform::new();
        platform.win64 = false;
        platform
            .files
            .insert("%ProgramW6432%\\v.exe".to_string(), "9.9".to_string());
        assert_eq!(
            get_product_version(&platform, "%ProgramFiles%\\v.exe"),
            Some("9.9".to_string())
        );
        // A 64-bit build does not try the other path.
        platform.win64 = true;
        assert_eq!(
            get_product_version(&platform, "%ProgramFiles%\\v.exe"),
            None
        );
    }

    #[test]
    fn the_paths_of_products_are_expanded_before_they_are_read() {
        let mut platform = FakePlatform::new();
        platform.list = Some(FakeList {
            initialize_ok: true,
            count: Some(1),
            items: vec![product("Vendor AV", "%ProgramFiles%\\v.exe", 0)],
            item_fails_at: None,
        });
        let calls = Rc::clone(&platform.expanded_calls);
        get_anti_virus_products(&platform, true, &WiringPrimitives, &Histograms::default());
        assert_eq!(*calls.borrow(), vec!["%ProgramFiles%\\v.exe".to_string()]);
    }
}
