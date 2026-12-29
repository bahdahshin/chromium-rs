// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/protocol_serializer.{h,cc}`.

use std::collections::BTreeMap;

use chromium_base::token::{Random, SystemRandom};
use components_leveldb_proto_s1::persisted_data::PersistedData;
use components_update_client_s1::activity_data_service::DATE_UNKNOWN;
use components_update_client_s1::protocol_definition::protocol_request;
use components_update_client_s1::update_query_params::UpdateQueryParams;
use components_update_client_s1::version::Version;
use components_zucchini_s2::utils::{
    get_architecture, is_valid_brand, is_valid_installer_attribute,
};

/// `base::ClampRound(base::SysInfo::AmountOfTotalPhysicalMemory().InGiBF())`.
/// Reads `MemTotal` from `/proc/meminfo`. Returns 0 if it cannot be read, as
/// C++ returns 0 bytes on failure.
fn get_physical_memory_gb() -> u32 {
    let bytes = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("MemTotal:"))
                .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        })
        // `MemTotal` is in kB.
        .map_or(0.0, |kib| kib as f64 * 1024.0);
    let gib = bytes / (1024.0 * 1024.0 * 1024.0);
    // `ClampRound` rounds half away from zero and clamps to the `int` range.
    let rounded = gib.round().clamp(0.0, f64::from(i32::MAX));
    rounded as u32
}

/// `GetOSVersion()` on Linux: `base::SysInfo().OperatingSystemVersion()`.
/// The kernel release, read from `/proc`. Empty if it cannot be read.
fn get_os_version() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|text| text.trim_end().to_string())
        .unwrap_or_default()
}

/// `GetServicePack()`: always empty.
fn get_service_pack() -> String {
    String::new()
}

/// `FilterBrandCode`: returns the brand if it is in the expected format, or an
/// empty string otherwise.
fn filter_brand_code(brand: &str) -> String {
    if is_valid_brand(brand.as_bytes()) {
        brand.to_string()
    } else {
        String::new()
    }
}

/// `FilterInstallerAttributes`: keeps only the attributes that are valid.
fn filter_installer_attributes(
    installer_attributes: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    installer_attributes
        .iter()
        .filter(|(name, value)| {
            is_valid_installer_attribute(&(name.as_bytes().to_vec(), value.as_bytes().to_vec()))
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
fn generate_random_v4_uuid(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_be_bytes());
    // Version 4 in the high nibble of byte 6, RFC 4122 variant in byte 8.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The CPU features that `MakeProtocolRequest` reports, from `base::CPU`.
/// Only x86 has them. On other architectures they are all false.
fn cpu_features() -> protocol_request::Hw {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        protocol_request::Hw {
            sse: std::arch::is_x86_feature_detected!("sse"),
            sse2: std::arch::is_x86_feature_detected!("sse2"),
            sse3: std::arch::is_x86_feature_detected!("sse3"),
            ssse3: std::arch::is_x86_feature_detected!("ssse3"),
            sse41: std::arch::is_x86_feature_detected!("sse4.1"),
            sse42: std::arch::is_x86_feature_detected!("sse4.2"),
            avx: std::arch::is_x86_feature_detected!("avx"),
            ..Default::default()
        }
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        protocol_request::Hw::default()
    }
}

/// `BuildUpdateCheckExtraRequestHeaders`. At most 30 app IDs are sent.
pub fn build_update_check_extra_request_headers(
    prod_id: &str,
    browser_version: &Version,
    ids: &[String],
    is_foreground: bool,
) -> BTreeMap<String, String> {
    // This number of extension ids results in an HTTP header length of about 1KB.
    const MAX_IDS_COUNT: usize = 30;
    let app_ids = &ids[..ids.len().min(MAX_IDS_COUNT)];
    let mut headers = BTreeMap::new();
    headers.insert(
        "X-Goog-Update-Updater".to_string(),
        format!("{prod_id}-{}", browser_version.get_string()),
    );
    headers.insert(
        "X-Goog-Update-Interactivity".to_string(),
        if is_foreground { "fg" } else { "bg" }.to_string(),
    );
    headers.insert("X-Goog-Update-AppId".to_string(), app_ids.join(","));
    headers
}

/// `MakeProtocolRequest`.
///
/// # Panics
///
/// Panics if `session_id` is not wrapped in braces, as `CHECK` does in C++.
/// Panics if an updater state value of `ismachine`, `autoupdatecheckenabled`
/// is neither `0` nor `1`.
#[allow(clippy::too_many_arguments)]
pub fn make_protocol_request(
    is_machine: bool,
    session_id: &str,
    prod_id: &str,
    browser_version: &str,
    channel: &str,
    os_long_name: &str,
    device_form_factor: &str,
    download_preference: &str,
    domain_joined: Option<bool>,
    additional_attributes: &BTreeMap<String, String>,
    updater_state_attributes: &BTreeMap<String, String>,
    apps: Vec<protocol_request::App>,
) -> protocol_request::Request {
    assert!(!session_id.is_empty());
    assert!(session_id.starts_with('{'));
    assert!(session_id.ends_with('}'));

    let mut request = protocol_request::Request {
        protocol_version: protocol_request::PROTOCOL_VERSION.to_string(),
        is_machine,
        // Session id and request id.
        session_id: session_id.to_string(),
        request_id: format!("{{{}}}", generate_random_v4_uuid(&SystemRandom)),
        updatername: prod_id.to_string(),
        updaterversion: browser_version.to_string(),
        prodversion: browser_version.to_string(),
        updaterchannel: channel.to_string(),
        prodchannel: channel.to_string(),
        operating_system: UpdateQueryParams::get_os().to_string(),
        arch: UpdateQueryParams::get_arch().to_string(),
        dlpref: download_preference.to_string(),
        domain_joined,
        additional_attributes: additional_attributes.clone(),
        // OS version and platform information.
        os: protocol_request::Os {
            platform: os_long_name.to_string(),
            version: get_os_version(),
            service_pack: get_service_pack(),
            arch: get_architecture(),
            device_form_factor: device_form_factor.to_string(),
        },
        apps,
        ..Default::default()
    };

    // HW platform information.
    request.hw = cpu_features();
    request.hw.physmemory = get_physical_memory_gb();

    if !updater_state_attributes.is_empty() {
        let mut updater = protocol_request::Updater::default();
        if let Some(value) = updater_state_attributes.get("name") {
            updater.name = value.clone();
        }
        if let Some(value) = updater_state_attributes.get("version") {
            updater.version = value.clone();
        }
        if let Some(value) = updater_state_attributes.get("ismachine") {
            assert!(value == "0" || value == "1");
            updater.is_machine = value != "0";
        }
        if let Some(value) = updater_state_attributes.get("autoupdatecheckenabled") {
            assert!(value == "0" || value == "1");
            updater.autoupdate_check_enabled = value != "0";
        }
        if let Some(value) = updater_state_attributes.get("laststarted") {
            if let Some(number) = chromium_base::strings::string_to_int::<i32>(value) {
                updater.last_started = Some(number);
            }
        }
        if let Some(value) = updater_state_attributes.get("lastchecked") {
            if let Some(number) = chromium_base::strings::string_to_int::<i32>(value) {
                updater.last_checked = Some(number);
            }
        }
        if let Some(value) = updater_state_attributes.get("updatepolicy") {
            if let Some(number) = chromium_base::strings::string_to_int::<i32>(value) {
                updater.update_policy = number;
            }
        }
        request.updater = Some(updater);
    }
    request
}

/// `MakeProtocolApp`. `enabled` is true when there are no disabled reasons.
#[allow(clippy::too_many_arguments)]
pub fn make_protocol_app(
    app_id: &str,
    version: &Version,
    ap: &str,
    brand_code: &str,
    install_id: &str,
    lang: &str,
    install_date: i32,
    install_source: &str,
    install_location: &str,
    installer_attributes: &BTreeMap<String, String>,
    cohort: &str,
    cohort_hint: &str,
    cohort_name: &str,
    release_channel: &str,
    disabled_reasons: &[i32],
    cached_hashes: &[String],
    update_check: Option<protocol_request::UpdateCheck>,
    data: &[protocol_request::Data],
    ping: Option<protocol_request::Ping>,
    events: Option<Vec<chromium_base::value::Dict>>,
) -> protocol_request::App {
    protocol_request::App {
        app_id: app_id.to_string(),
        version: version.get_string(),
        ap: ap.to_string(),
        installer_attributes: filter_installer_attributes(installer_attributes),
        lang: lang.to_string(),
        brand_code: filter_brand_code(brand_code),
        install_date,
        install_id: install_id.to_string(),
        install_source: install_source.to_string(),
        install_location: install_location.to_string(),
        cohort: cohort.to_string(),
        cohort_hint: cohort_hint.to_string(),
        cohort_name: cohort_name.to_string(),
        release_channel: release_channel.to_string(),
        enabled: Some(disabled_reasons.is_empty()),
        disabled_reasons: Some(disabled_reasons.to_vec()),
        update_check,
        data: data.to_vec(),
        ping,
        events,
        cached_hashes: cached_hashes.to_vec(),
    }
}

/// `MakeProtocolUpdateCheck`.
pub fn make_protocol_update_check(
    is_update_disabled: bool,
    target_version_prefix: &str,
    rollback_allowed: bool,
    same_version_update_allowed: bool,
) -> protocol_request::UpdateCheck {
    protocol_request::UpdateCheck {
        is_update_disabled,
        target_version_prefix: target_version_prefix.to_string(),
        rollback_allowed,
        same_version_update_allowed,
    }
}

/// `MakeProtocolPing`. The "active" fields are only set when `active` is true.
pub fn make_protocol_ping(
    app_id: &str,
    metadata: &dyn PersistedData,
    active: bool,
) -> protocol_request::Ping {
    let mut ping = protocol_request::Ping {
        ping_freshness: metadata.get_ping_freshness(app_id),
        ..Default::default()
    };
    if active {
        let date_last_active = metadata.get_date_last_active(app_id);
        if date_last_active != DATE_UNKNOWN {
            ping.date_last_active = Some(date_last_active);
        } else {
            ping.days_since_last_active_ping = Some(metadata.get_days_since_last_active(app_id));
        }
    }
    let date_last_roll_call = metadata.get_date_last_roll_call(app_id);
    if date_last_roll_call != DATE_UNKNOWN {
        ping.date_last_roll_call = Some(date_last_roll_call);
    } else {
        ping.days_since_last_roll_call = metadata.get_days_since_last_roll_call(app_id);
    }
    ping
}

/// `ProtocolSerializer`: turns a request into the wire format.
pub trait ProtocolSerializer {
    fn serialize(&self, request: &protocol_request::Request) -> String;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_update_check_extra_request_headers_matches_cpp() {
        let version = Version::parse("30.0");
        let mut headers =
            build_update_check_extra_request_headers("fake_prodid", &version, &[], true);
        assert_eq!(headers["X-Goog-Update-Updater"], "fake_prodid-30.0");
        assert_eq!(headers["X-Goog-Update-Interactivity"], "fg");
        assert!(headers["X-Goog-Update-AppId"].is_empty());

        headers = build_update_check_extra_request_headers("fake_prodid", &version, &[], false);
        assert_eq!(headers["X-Goog-Update-Updater"], "fake_prodid-30.0");
        assert_eq!(headers["X-Goog-Update-Interactivity"], "bg");
        assert!(headers["X-Goog-Update-AppId"].is_empty());

        let one = vec!["jebgalgnebhfojomionfpkfelancnnkf".to_string()];
        headers = build_update_check_extra_request_headers("fake_prodid", &version, &one, true);
        assert_eq!(headers["X-Goog-Update-Updater"], "fake_prodid-30.0");
        assert_eq!(headers["X-Goog-Update-Interactivity"], "fg");
        assert_eq!(
            headers["X-Goog-Update-AppId"],
            "jebgalgnebhfojomionfpkfelancnnkf"
        );

        let two = vec![
            "jebgalgnebhfojomionfpkfelancnnkf".to_string(),
            "ihfokbkgjpifbbojhneepfflplebdkc".to_string(),
        ];
        headers = build_update_check_extra_request_headers("fake_prodid", &version, &two, true);
        assert_eq!(
            headers["X-Goog-Update-AppId"],
            "jebgalgnebhfojomionfpkfelancnnkf,ihfokbkgjpifbbojhneepfflplebdkc"
        );

        // Only 30 extension ids are joined in the headers.
        let forty = vec!["jebgalgnebhfojomionfpkfelancnnkf".to_string(); 40];
        headers = build_update_check_extra_request_headers("fake_prodid", &version, &forty, true);
        assert_eq!(
            headers["X-Goog-Update-AppId"],
            vec!["jebgalgnebhfojomionfpkfelancnnkf"; 30].join(",")
        );
    }

    #[test]
    fn random_v4_uuid_has_version_and_variant() {
        struct Fixed;
        impl Random for Fixed {
            fn next_u64(&self) -> u64 {
                u64::MAX
            }
        }
        assert_eq!(
            generate_random_v4_uuid(&Fixed),
            "ffffffff-ffff-4fff-bfff-ffffffffffff"
        );
    }

    #[test]
    fn filter_brand_code_keeps_only_valid_brands() {
        assert_eq!(filter_brand_code("BRND"), "BRND");
        assert_eq!(filter_brand_code(""), "");
        assert_eq!(filter_brand_code("BRN1"), "");
        assert_eq!(filter_brand_code("TOOLONG"), "");
    }

    #[test]
    fn protocol_request_is_built_with_fixed_session_id() {
        let request = make_protocol_request(
            true,
            "{15160585-8ADE-4D3C-839B-1281A6035D1F}",
            "prod_id",
            "1.0",
            "channel",
            "OS",
            "form_factor",
            "cacheable",
            Some(false),
            &BTreeMap::new(),
            &BTreeMap::new(),
            Vec::new(),
        );
        assert_eq!(request.protocol_version, "4.0");
        assert!(request.is_machine);
        assert_eq!(request.updatername, "prod_id");
        assert_eq!(request.prodchannel, "channel");
        assert_eq!(request.os.platform, "OS");
        assert_eq!(request.os.device_form_factor, "form_factor");
        assert_eq!(request.dlpref, "cacheable");
        assert_eq!(request.domain_joined, Some(false));
        assert!(request.updater.is_none());
        assert!(request.request_id.starts_with('{') && request.request_id.ends_with('}'));
        assert_eq!(request.request_id.len(), 38);
    }

    #[test]
    #[should_panic]
    fn session_id_must_be_braced() {
        make_protocol_request(
            false,
            "no-braces",
            "",
            "",
            "",
            "",
            "",
            "",
            None,
            &BTreeMap::new(),
            &BTreeMap::new(),
            Vec::new(),
        );
    }
}
