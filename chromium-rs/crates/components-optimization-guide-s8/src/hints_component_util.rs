// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/optimization_guide/core/filters/hints_component_util.h` and
//! `.cc`.
//!
//! The C++ compiles regular expressions with `re2::RE2`, a third-party library.
//! Here the caller supplies a [`RegexEngine`] (from `components-policy-s3`).
//! A pattern that the engine rejects is the C++ `!ok()` RE2.
//!
//! The C++ reads the component file with `base::ReadFileToString`. Here
//! [`process_hints_component`] reads it with `std::fs::read`. A file that is
//! not readable gives the same result.
//!
//! `DCHECK`s on the component data are not checked here: the data comes from
//! the server, and the code reports the same results as in a release build.

use std::rc::Rc;
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_proto::components::optimization_guide::proto::hints::{
    Configuration, OptimizationFilter as ProtoOptimizationFilter,
};
use chromium_proto::wire::Message;
use components_optimization_guide_s1::hints_component_info::HintsComponentInfo;
use components_optimization_guide_s2::bloom_filter::BloomFilter;
use components_optimization_guide_s2::optimization_filter::{OptimizationFilter, RegexpList};
use components_policy_s3::schema::{CompiledRegex, RegexEngine};
use crypto_s1::primitives::Primitives;

/// `kProcessHintsComponentResultHistogramString`.
const PROCESS_HINTS_COMPONENT_RESULT_HISTOGRAM: &str = "OptimizationGuide.ProcessHintsResult";

/// `kComponentHintsUpdatedResultHistogramString`: the local histogram used to
/// record that the component hints are stored in the cache and are ready for
/// use.
pub const COMPONENT_HINTS_UPDATED_RESULT_HISTOGRAM_STRING: &str =
    "OptimizationGuide.UpdateComponentHints.Result";

/// `kMaxServerBloomFilterByteSize`: a client-side safety limit for RAM use, in
/// case the server sends too large a bloom filter. 250 KB.
pub const MAX_SERVER_BLOOM_FILTER_BYTE_SIZE: u64 = 250 * 1024;

/// `kMaxServerBloomFilterBits`.
pub const MAX_SERVER_BLOOM_FILTER_BITS: u64 = MAX_SERVER_BLOOM_FILTER_BYTE_SIZE * 8;

/// `ProcessHintsComponentResult`. Used in UMA histograms, so the order of the
/// enumerators must not change. Keep in sync with
/// `OptimizationGuideProcessHintsResult` in `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProcessHintsComponentResult {
    Success = 0,
    FailedInvalidParameters = 1,
    FailedReadingFile = 2,
    FailedInvalidConfiguration = 3,
    DeprecatedFailedFinishProcessing = 4,
    SkippedProcessingHints = 5,
    ProcessedNoHints = 6,
    FailedPreviouslyAttemptedVersionInvalid = 7,
}

/// `ProcessHintsComponentResult::kMaxValue`.
pub const PROCESS_HINTS_COMPONENT_RESULT_MAX_VALUE: ProcessHintsComponentResult =
    ProcessHintsComponentResult::FailedPreviouslyAttemptedVersionInvalid;

/// `OptimizationFilterStatus`. Used in UMA histograms, so the order of the
/// enumerators must not change. Keep in sync with
/// `OptimizationGuideOptimizationFilterStatus` in
/// `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptimizationFilterStatus {
    FoundServerFilterConfig,
    CreatedServerFilter,
    FailedServerFilterBadConfig,
    FailedServerFilterTooBig,
    FailedServerFilterDuplicateConfig,
    InvalidRegexp,
}

/// `OptimizationFilterStatus::kMaxValue`.
pub const OPTIMIZATION_FILTER_STATUS_MAX_VALUE: OptimizationFilterStatus =
    OptimizationFilterStatus::InvalidRegexp;

/// `PopulateProcessHintsComponentResultIfSet`: sets `out_result` if it was
/// provided.
fn populate_process_hints_component_result_if_set(
    result: ProcessHintsComponentResult,
    out_result: &mut Option<&mut ProcessHintsComponentResult>,
) {
    if let Some(out) = out_result.as_deref_mut() {
        *out = result;
    }
}

/// `PopulateOptimizationFilterStatusIfSet`: sets `out_status` if it was
/// provided.
fn populate_optimization_filter_status_if_set(
    status: OptimizationFilterStatus,
    out_status: &mut Option<&mut OptimizationFilterStatus>,
) {
    if let Some(out) = out_status.as_deref_mut() {
        *out = status;
    }
}

/// `RegexEngine` results wrapped as the boxed patterns of a [`RegexpList`].
struct SharedRegex(Arc<dyn CompiledRegex>);

impl CompiledRegex for SharedRegex {
    fn partial_match(&self, text: &str) -> bool {
        self.0.partial_match(text)
    }
}

/// `RecordProcessHintsComponentResult`.
pub fn record_process_hints_component_result(
    histograms: &Histograms,
    result: ProcessHintsComponentResult,
) {
    histograms.record(
        PROCESS_HINTS_COMPONENT_RESULT_HISTOGRAM,
        i64::from(result as i32),
    );
}

/// `ProcessBloomFilter`: builds a valid bloom filter from `optimization_filter`.
/// Returns `None` if the filter is not valid.
fn process_bloom_filter(
    optimization_filter: &ProtoOptimizationFilter,
    out_status: &mut Option<&mut OptimizationFilterStatus>,
) -> Option<BloomFilter> {
    let bloom_filter_proto = optimization_filter.bloom_filter();
    let num_bits = bloom_filter_proto.num_bits();
    let data = bloom_filter_proto.data.as_deref();
    let data_len = data.map_or(0, <[u8]>::len);
    let has_data = data.is_some();
    if !has_data || num_bits == 0 || u64::from(num_bits) > (data_len as u64) * 8 {
        // "Bloom filter config issue"
        populate_optimization_filter_status_if_set(
            OptimizationFilterStatus::FailedServerFilterBadConfig,
            out_status,
        );
        return None;
    }

    if u64::from(num_bits) > MAX_SERVER_BLOOM_FILTER_BITS {
        // "Bloom filter data exceeds maximum size"
        populate_optimization_filter_status_if_set(
            OptimizationFilterStatus::FailedServerFilterTooBig,
            out_status,
        );
        return None;
    }

    let bloom_filter = BloomFilter::with_filter_data(
        bloom_filter_proto.num_hash_functions(),
        num_bits,
        bloom_filter_proto.data(),
    );
    populate_optimization_filter_status_if_set(
        OptimizationFilterStatus::CreatedServerFilter,
        out_status,
    );
    Some(bloom_filter)
}

/// `ProcessRegexps`: compiles every pattern of `regexps_list`. Returns `None`
/// at the first pattern that does not compile.
fn process_regexps(
    regex_engine: &dyn RegexEngine,
    regexps_list: &[String],
    out_status: &mut Option<&mut OptimizationFilterStatus>,
) -> Option<RegexpList> {
    let mut regexps: RegexpList = Vec::new();
    for pattern in regexps_list {
        match regex_engine.compile(pattern) {
            Ok(compiled) => regexps.push(Box::new(SharedRegex(compiled))),
            Err(_) => {
                populate_optimization_filter_status_if_set(
                    OptimizationFilterStatus::InvalidRegexp,
                    out_status,
                );
                return None;
            }
        }
    }
    populate_optimization_filter_status_if_set(
        OptimizationFilterStatus::CreatedServerFilter,
        out_status,
    );
    Some(regexps)
}

/// `ProcessHintsComponent`: reads and parses the hints component. Returns the
/// configuration, or `None`. If `out_result` is given, it is set to the result.
pub fn process_hints_component(
    component_info: &HintsComponentInfo,
    mut out_result: Option<&mut ProcessHintsComponentResult>,
) -> Option<Configuration> {
    let out_result = &mut out_result;
    if !component_info.version.is_valid() || component_info.path.as_os_str().is_empty() {
        populate_process_hints_component_result_if_set(
            ProcessHintsComponentResult::FailedInvalidParameters,
            out_result,
        );
        return None;
    }

    let Ok(binary_pb) = std::fs::read(&component_info.path) else {
        populate_process_hints_component_result_if_set(
            ProcessHintsComponentResult::FailedReadingFile,
            out_result,
        );
        return None;
    };

    let Ok(proto_configuration) = Configuration::decode(&binary_pb) else {
        populate_process_hints_component_result_if_set(
            ProcessHintsComponentResult::FailedInvalidConfiguration,
            out_result,
        );
        return None;
    };

    populate_process_hints_component_result_if_set(
        ProcessHintsComponentResult::Success,
        out_result,
    );
    Some(proto_configuration)
}

/// `ProcessOptimizationFilter`: validates and parses `optimization_filter_proto`
/// and creates the filter that answers whether an optimization type applies to
/// a navigation.
///
/// `regex_engine` compiles the patterns. `primitives` computes the SHA-256
/// digest that the SHA-256 bloom filter format needs, as in
/// [`OptimizationFilter::new`].
pub fn process_optimization_filter(
    optimization_filter_proto: &ProtoOptimizationFilter,
    regex_engine: &dyn RegexEngine,
    primitives: Option<Rc<dyn Primitives>>,
    out_status: Option<&mut OptimizationFilterStatus>,
) -> Option<OptimizationFilter> {
    let mut out_status = out_status;
    let status = &mut out_status;

    let mut bloom_filter = None;
    if optimization_filter_proto.has_bloom_filter() {
        bloom_filter = Some(process_bloom_filter(optimization_filter_proto, status)?);
    }

    let mut regexps = None;
    if !optimization_filter_proto.regexps.is_empty() {
        regexps = Some(process_regexps(
            regex_engine,
            &optimization_filter_proto.regexps,
            status,
        )?);
    }

    let mut exclusion_regexps = None;
    if !optimization_filter_proto.exclusion_regexps.is_empty() {
        exclusion_regexps = Some(process_regexps(
            regex_engine,
            &optimization_filter_proto.exclusion_regexps,
            status,
        )?);
    }

    Some(OptimizationFilter::new(
        bloom_filter,
        regexps,
        exclusion_regexps,
        optimization_filter_proto.skip_host_suffix_checking(),
        optimization_filter_proto.bloom_filter_format(),
        primitives,
    ))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;

    use chromium_proto::components::optimization_guide::proto::hints::{
        BloomFilter as ProtoBloomFilter, BloomFilterFormat, Configuration, Hint,
        OptimizationFilter as ProtoOptimizationFilter,
    };
    use chromium_proto::wire::Message;
    use components_policy_s3::schema::{CompiledRegex, RegexEngine};
    use components_update_client_s1::version::Version;
    use crypto_s1::reference::ReferencePrimitives;
    use url_s2::gurl::GURL;

    use super::*;

    /// A stand-in for `re2::RE2`: a pattern matches the text that contains it,
    /// and a pattern with an unclosed bracket does not compile. The tests only
    /// use such patterns.
    struct SubstringRegex(String);

    impl CompiledRegex for SubstringRegex {
        fn partial_match(&self, text: &str) -> bool {
            text.contains(self.0.as_str())
        }
    }

    struct SubstringRegexEngine;

    impl RegexEngine for SubstringRegexEngine {
        fn compile(&self, pattern: &str) -> Result<Arc<dyn CompiledRegex>, String> {
            if pattern.contains('[') {
                return Err(format!("missing ]: {pattern}"));
            }
            Ok(Arc::new(SubstringRegex(pattern.to_string())))
        }
    }

    const FILE_NAME: &str = "somefile.pb";

    /// A directory that only this test uses.
    fn temp_dir(test_name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hints_component_util_{}_{test_name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn gurl(url: &str) -> GURL {
        url_parse_s1::gurl(url)
    }

    fn bloom_proto(
        num_hash_functions: u32,
        num_bits: u32,
        filter: &BloomFilter,
    ) -> ProtoBloomFilter {
        ProtoBloomFilter {
            num_hash_functions: Some(num_hash_functions),
            num_bits: Some(num_bits),
            data: Some(filter.bytes().clone()),
            ..Default::default()
        }
    }

    fn component_info(version: &str, path: &Path) -> HintsComponentInfo {
        HintsComponentInfo::new(Version::parse(version), path.to_path_buf())
    }

    #[test]
    fn record_result_is_recorded() {
        let histograms = Histograms::default();
        record_process_hints_component_result(&histograms, ProcessHintsComponentResult::Success);
        assert_eq!(
            histograms.samples("OptimizationGuide.ProcessHintsResult"),
            vec![0]
        );
    }

    #[test]
    fn process_hints_component_invalid_version() {
        let mut result = ProcessHintsComponentResult::Success;
        let config = process_hints_component(
            &HintsComponentInfo::new(Version::parse(""), PathBuf::from(FILE_NAME)),
            Some(&mut result),
        );
        assert!(config.is_none());
        assert_eq!(result, ProcessHintsComponentResult::FailedInvalidParameters);
    }

    #[test]
    fn process_hints_component_invalid_path() {
        let mut result = ProcessHintsComponentResult::Success;
        let config = process_hints_component(
            &HintsComponentInfo::new(Version::parse("1.0.0.0"), PathBuf::new()),
            Some(&mut result),
        );
        assert!(config.is_none());
        assert_eq!(result, ProcessHintsComponentResult::FailedInvalidParameters);
    }

    #[test]
    fn process_hints_component_invalid_file() {
        let mut result = ProcessHintsComponentResult::Success;
        let config = process_hints_component(
            &component_info("1.0.0", Path::new(FILE_NAME)),
            Some(&mut result),
        );
        assert!(config.is_none());
        assert_eq!(result, ProcessHintsComponentResult::FailedReadingFile);
    }

    #[test]
    fn process_hints_component_not_a_config_in_file() {
        let dir = temp_dir("not_a_config");
        let file_path = dir.join(FILE_NAME);
        std::fs::write(&file_path, b"boo").expect("write file");

        let mut result = ProcessHintsComponentResult::Success;
        let config =
            process_hints_component(&component_info("1.0.0", &file_path), Some(&mut result));
        assert!(config.is_none());
        assert_eq!(
            result,
            ProcessHintsComponentResult::FailedInvalidConfiguration
        );
    }

    #[test]
    fn process_hints_component_success() {
        let dir = temp_dir("success");
        let file_path = dir.join(FILE_NAME);
        let config = Configuration {
            hints: vec![Hint {
                key: Some("google.com".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&file_path, config.encode()).expect("write file");

        let mut result = ProcessHintsComponentResult::FailedInvalidParameters;
        let processed =
            process_hints_component(&component_info("1.0.0", &file_path), Some(&mut result))
                .expect("the config parses");
        assert_eq!(processed.hints.len(), 1);
        assert_eq!(processed.hints[0].key(), "google.com");
        assert_eq!(result, ProcessHintsComponentResult::Success);
    }

    #[test]
    fn process_hints_component_success_no_result_provided_does_not_crash() {
        let dir = temp_dir("no_result");
        let file_path = dir.join(FILE_NAME);
        let config = Configuration {
            hints: vec![Hint {
                key: Some("google.com".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&file_path, config.encode()).expect("write file");

        let processed = process_hints_component(&component_info("1.0.0", &file_path), None)
            .expect("the config parses");
        assert_eq!(processed.hints.len(), 1);
        assert_eq!(processed.hints[0].key(), "google.com");
    }

    /// A filter over "host.com", with 7 hash functions and 1234 bits.
    fn host_com_bloom_filter() -> BloomFilter {
        let mut bloom_filter = BloomFilter::new(7, 1234);
        bloom_filter.add(b"host.com");
        bloom_filter
    }

    #[test]
    fn process_optimization_filter_creates_bloom_filter() {
        let bloom_filter = host_com_bloom_filter();
        let filter_proto = ProtoOptimizationFilter {
            bloom_filter: Some(bloom_proto(7, 1234, &bloom_filter)),
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::CreatedServerFilter);
        let filter = filter.expect("the filter is created");
        assert!(filter.matches(&gurl("https://m.host.com")));
    }

    #[test]
    fn process_optimization_filter_with_hashed_input() {
        // google.com
        let mut bloom_filter = BloomFilter::new(7, 1234);
        bloom_filter.add(b"D4C9D9027326271A89CE51FCAF328ED673F17BE33469FF979E8AB8DD501E664F");
        let filter_proto = ProtoOptimizationFilter {
            bloom_filter_format: Some(BloomFilterFormat::BLOOM_FILTER_FORMAT_SHA256),
            bloom_filter: Some(bloom_proto(7, 1234, &bloom_filter)),
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            Some(Rc::new(ReferencePrimitives)),
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::CreatedServerFilter);
        let filter = filter.expect("the filter is created");
        assert!(!filter.matches(&gurl("https://m.host.com")));
        assert!(filter.matches(&gurl("https://google.com")));
    }

    #[test]
    fn process_optimization_filter_with_bad_num_bits() {
        let bloom_filter = host_com_bloom_filter();
        let too_many_bits = (bloom_filter.bytes().len() * 8 + 1) as u32;
        let filter_proto = ProtoOptimizationFilter {
            bloom_filter: Some(bloom_proto(7, too_many_bits, &bloom_filter)),
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(
            status,
            OptimizationFilterStatus::FailedServerFilterBadConfig
        );
        assert!(filter.is_none());
    }

    #[test]
    fn process_optimization_filter_with_regexps() {
        let filter_proto = ProtoOptimizationFilter {
            regexps: vec!["test".to_string()],
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::CreatedServerFilter);
        let filter = filter.expect("the filter is created");
        assert!(filter.matches(&gurl("https://test.com")));
    }

    #[test]
    fn process_optimization_filter_with_exclusion_regexps() {
        let filter_proto = ProtoOptimizationFilter {
            exclusion_regexps: vec!["test".to_string()],
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::CreatedServerFilter);
        let filter = filter.expect("the filter is created");
        assert!(!filter.matches(&gurl("https://test.com")));
    }

    #[test]
    fn process_optimization_filter_with_invalid_regexps() {
        let filter_proto = ProtoOptimizationFilter {
            regexps: vec!["test[".to_string()],
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::InvalidRegexp);
        assert!(filter.is_none());
    }

    #[test]
    fn process_optimization_filter_invalid_regexps_overrides_bloom_filter_status() {
        let bloom_filter = host_com_bloom_filter();
        let filter_proto = ProtoOptimizationFilter {
            regexps: vec!["test[".to_string()],
            bloom_filter: Some(bloom_proto(7, 1234, &bloom_filter)),
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::InvalidRegexp);
        assert!(filter.is_none());
    }

    #[test]
    fn process_optimization_filter_invalid_exclusion_regexps_overrides_bloom_filter_status() {
        let bloom_filter = host_com_bloom_filter();
        let filter_proto = ProtoOptimizationFilter {
            exclusion_regexps: vec!["test[".to_string()],
            bloom_filter: Some(bloom_proto(7, 1234, &bloom_filter)),
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::InvalidRegexp);
        assert!(filter.is_none());
    }

    #[test]
    fn process_optimization_filter_with_too_large_filter() {
        let too_many_bits = (MAX_SERVER_BLOOM_FILTER_BITS + 1) as u32;
        let bloom_filter = {
            let mut filter = BloomFilter::new(7, too_many_bits);
            filter.add(b"host.com");
            filter
        };
        let filter_proto = ProtoOptimizationFilter {
            bloom_filter: Some(bloom_proto(7, too_many_bits, &bloom_filter)),
            ..Default::default()
        };
        let mut status = OptimizationFilterStatus::FoundServerFilterConfig;
        let filter = process_optimization_filter(
            &filter_proto,
            &SubstringRegexEngine,
            None,
            Some(&mut status),
        );
        assert_eq!(status, OptimizationFilterStatus::FailedServerFilterTooBig);
        assert!(filter.is_none());
    }

    #[test]
    fn process_optimization_filter_no_result_provided_does_not_crash() {
        let bloom_filter = host_com_bloom_filter();
        let filter_proto = ProtoOptimizationFilter {
            bloom_filter: Some(bloom_proto(7, 1234, &bloom_filter)),
            ..Default::default()
        };
        let filter = process_optimization_filter(&filter_proto, &SubstringRegexEngine, None, None)
            .expect("the filter is created");
        assert!(filter.matches(&gurl("https://m.host.com")));
    }

    #[test]
    fn process_optimization_filter_skip_host_suffix_checking_is_propagated() {
        let bloom_filter = host_com_bloom_filter();
        let filter_proto = ProtoOptimizationFilter {
            skip_host_suffix_checking: Some(true),
            bloom_filter: Some(bloom_proto(7, 1234, &bloom_filter)),
            ..Default::default()
        };
        let filter = process_optimization_filter(&filter_proto, &SubstringRegexEngine, None, None)
            .expect("the filter is created");
        assert!(!filter.matches(&gurl("https://m.host.com")));
    }
}
