// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/execution/processing/uma_feature_processor.{h,cc}`.
//!
//! [`UmaFeatureProcessor`] takes a list of UMA features, fetches their samples
//! from the database and computes the input tensors of the model.
//!
//! ## Differences from the C++
//!
//! - The C++ class derives from `QueryProcessor`, whose `process` gets only the
//!   marker trait `input_delegate::FeatureProcessorState`. That trait has no
//!   methods, so the processor cannot read the error flag or set an error
//!   through it. The processor therefore has the inherent method
//!   [`UmaFeatureProcessor::process_state`], which takes the state as
//!   [`UmaProcessorState`], and it does not implement `QueryProcessor`.
//! - The storage service is the trait [`UmaStorage`]. Its
//!   `ukm_database` returns `None` where the C++ returns a null pointer.
//! - The feature flags are read from the [`FeatureList`] that the constructor
//!   takes, as `base::FeatureList::IsEnabled` reads the global one in C++.
//! - Posted callbacks run in the task queue that [`UmaFeatureProcessor::process_state`]
//!   gets, which is the current sequence in C++.
//! - The `Data` struct of `feature_list_query_processor.h` keeps only the two
//!   feature fields that this processor reads.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::feature::FeatureList;
use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::aggregation::Aggregation;
use chromium_proto::components::segmentation_platform::public::proto::model_metadata::{
    InputFeature, TrainingOutput, UMAFeature,
};
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::{
    FeatureIndex, IndexedTensors,
};
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s1::public::types::processed_value::ProcessedValue;
use components_segmentation_platform_s2::internal::database::signal_database::{
    DbEntry, SignalDatabase,
};
use components_segmentation_platform_s2::internal::database::ukm_database::{
    CustomSqlQuery, QueryList, UkmDatabase,
};
use components_segmentation_platform_s2::internal::execution::processing::query_processor::QueryProcessorCallback;
use components_segmentation_platform_s2::public::features::{
    SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE, SEGMENTATION_PLATFORM_UMA_FROM_SQL_DB,
};
use components_segmentation_platform_s3::internal::metadata::metadata_utils::{
    validate_metadata_uma_feature, ValidationResult,
};
use components_segmentation_platform_s5::segmentation_platform::internal::execution::processing::feature_aggregator::FeatureAggregator;
use components_segmentation_platform_s6::segmentation_platform::internal::stats::{
    self, FeatureProcessingError,
};
use components_variations_s4::feature_processor_state::FeatureProcessorState;

/// The part of `processing::Data` that the UMA processor reads: one input
/// feature or one training output, which holds a UMA feature.
#[derive(Clone, Debug, Default)]
pub struct Data {
    /// `input_feature`.
    pub input_feature: Option<InputFeature>,
    /// `output_feature`.
    pub output_feature: Option<TrainingOutput>,
}

impl Data {
    /// `Data(proto::InputFeature)`.
    pub fn from_input(input: InputFeature) -> Self {
        Self {
            input_feature: Some(input),
            output_feature: None,
        }
    }

    /// `Data(proto::TrainingOutput)`.
    pub fn from_output(output: TrainingOutput) -> Self {
        Self {
            input_feature: None,
            output_feature: Some(output),
        }
    }

    /// `GetAsUMA(data)`: the UMA feature of the input or of the output. `None`
    /// when the data has neither, which the C++ DCHECK rules out.
    fn uma_feature(&self) -> Option<&UMAFeature> {
        if let Some(input) = &self.input_feature {
            return Some(input.uma_feature());
        }
        self.output_feature
            .as_ref()
            .map(|output| output.uma_output().uma_feature())
    }

    /// The UMA feature, or the default one (of unknown signal type, which
    /// validation rejects) when there is none.
    fn uma_feature_or_default(&self) -> UMAFeature {
        self.uma_feature().cloned().unwrap_or_default()
    }
}

/// The part of `processing::FeatureProcessorState` that the UMA processor
/// calls: the error flag and `SetError`.
pub trait UmaProcessorState {
    /// `error()`.
    fn error(&self) -> bool;

    /// `SetError(error)`, with the message that the C++ logs.
    fn set_error(&mut self, error: FeatureProcessingError, message: &str);
}

impl UmaProcessorState for FeatureProcessorState {
    fn error(&self) -> bool {
        FeatureProcessorState::error(self)
    }

    fn set_error(&mut self, error: FeatureProcessingError, message: &str) {
        FeatureProcessorState::set_error(self, error, message);
    }
}

/// The parts of `StorageService` that the UMA processor uses.
pub trait UmaStorage {
    /// `signal_database()`.
    fn signal_database(&self) -> Rc<RefCell<dyn SignalDatabase>>;

    /// `ukm_data_manager()->GetUkmDatabase()`, or `None` when the manager has
    /// no UKM database.
    fn ukm_database(&self) -> Option<Rc<RefCell<dyn UkmDatabase>>>;
}

/// The hash of a metric name, as `base::HashMetricName` gives it. The metadata
/// validation takes it.
pub struct BaseMetricNameHasher;

impl MetricNameHasher for BaseMetricNameHasher {
    fn hash_metric_name(&self, name: &str) -> u64 {
        hash_metric_name(name)
    }
}

/// `UmaFeatureProcessor`: a query processor that takes a list of UMA features,
/// fetches the UMA histogram and user action samples from the database, and
/// computes a result tensor for each feature.
pub struct UmaFeatureProcessor {
    inner: Rc<RefCell<Inner>>,
}

/// The state that the asynchronous callbacks of the processor share. The C++
/// callbacks hold a `WeakPtr` to the processor; here they hold a `Weak` to
/// this state, so they stop when the processor is dropped.
struct Inner {
    /// `uma_features_`, in index order. The processing takes the first one.
    uma_features: BTreeMap<FeatureIndex, Data>,
    /// `weak_storage_service_`.
    weak_storage_service: Weak<dyn UmaStorage>,
    /// `profile_id_`.
    profile_id: String,
    /// `feature_aggregator_`.
    feature_aggregator: Rc<dyn FeatureAggregator>,
    /// `prediction_time_`.
    prediction_time: Time,
    /// `observation_time_`.
    observation_time: Time,
    /// `bucket_duration_`.
    bucket_duration: TimeDelta,
    /// `segment_id_`.
    segment_id: SegmentId,
    /// `is_output_`.
    is_output: bool,
    /// `is_batch_processing_enabled_`.
    is_batch_processing_enabled: bool,
    /// `use_sql_database_`.
    use_sql_database: bool,
    /// `callback_`. `None` after it ran.
    callback: Option<QueryProcessorCallback>,
    /// `result_`.
    result: IndexedTensors,
    /// The queue that the final callback is posted to.
    task_queue: Option<Rc<TaskQueue>>,
}

impl UmaFeatureProcessor {
    /// `UmaFeatureProcessor(uma_features, storage_service, profile_id,
    /// feature_aggregator, prediction_time, observation_time, bucket_duration,
    /// segment_id, is_output)`. The two feature flags are read from
    /// `feature_list` here, as the C++ constructor reads them.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        uma_features: BTreeMap<FeatureIndex, Data>,
        storage_service: &Rc<dyn UmaStorage>,
        profile_id: &str,
        feature_aggregator: Rc<dyn FeatureAggregator>,
        prediction_time: Time,
        observation_time: Time,
        bucket_duration: TimeDelta,
        segment_id: SegmentId,
        is_output: bool,
        feature_list: &FeatureList,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                uma_features,
                weak_storage_service: Rc::downgrade(storage_service),
                profile_id: profile_id.to_owned(),
                feature_aggregator,
                prediction_time,
                observation_time,
                bucket_duration,
                segment_id,
                is_output,
                is_batch_processing_enabled: feature_list
                    .is_enabled(&SEGMENTATION_PLATFORM_SIGNAL_DB_CACHE),
                use_sql_database: feature_list.is_enabled(&SEGMENTATION_PLATFORM_UMA_FROM_SQL_DB),
                callback: None,
                result: IndexedTensors::new(),
                task_queue: None,
            })),
        }
    }

    /// `Process(feature_processor_state, callback)`. The callback gets the
    /// tensors in `task_queue`, or in the call to the database callback when
    /// the SQL database answers.
    ///
    /// # Panics
    ///
    /// Panics when the SQL database is used and the storage has none, or when
    /// the storage service is gone. The C++ `CHECK`s the same.
    pub fn process_state(
        &mut self,
        state: &mut dyn UmaProcessorState,
        task_queue: Rc<TaskQueue>,
        callback: QueryProcessorCallback,
    ) {
        let rc = Rc::clone(&self.inner);
        {
            let mut inner = rc.borrow_mut();
            inner.callback = Some(callback);
            inner.task_queue = Some(task_queue);

            // Validate the proto::UMAFeature metadata. The C++ also computes the
            // largest bucket count, which it does not use.
            let invalid = inner.uma_features.values().any(|data| {
                let feature = data.uma_feature_or_default();
                validate_metadata_uma_feature(&feature, &BaseMetricNameHasher)
                    != ValidationResult::ValidationSuccess
            });
            if invalid {
                state.set_error(FeatureProcessingError::UmaValidationError, "");
                inner.post_result();
                return;
            }

            if inner.use_sql_database {
                assert!(
                    inner.storage().and_then(|s| s.ukm_database()).is_some(),
                    "UmaFeatureProcessor needs the UKM database to use the SQL database"
                );
            }
        }

        let (use_sql, batch) = {
            let inner = rc.borrow();
            (inner.use_sql_database, inner.is_batch_processing_enabled)
        };
        if use_sql {
            process_using_sql_database(&rc, state);
        } else if batch {
            process_on_got_all_samples(&rc, state);
        } else {
            process_next_feature(&rc);
        }
    }
}

impl Inner {
    /// The storage service. `None` when it was dropped.
    fn storage(&self) -> Option<Rc<dyn UmaStorage>> {
        self.weak_storage_service.upgrade()
    }

    /// `GetSignalDatabase()`.
    ///
    /// # Panics
    ///
    /// Panics when the storage service is gone.
    fn signal_database(&self) -> Rc<RefCell<dyn SignalDatabase>> {
        let storage = self
            .storage()
            .expect("the storage service of the UMA processor is gone");
        storage.signal_database()
    }

    /// `GetUkmDatabase()`: `None` when there is no UKM database.
    fn ukm_database(&self) -> Option<Rc<RefCell<dyn UkmDatabase>>> {
        self.storage().and_then(|storage| storage.ukm_database())
    }

    /// `GetStartAndEndTime(bucket_count, start_time, end_time)`.
    fn start_and_end_time(&self, bucket_count: u64) -> (Time, Time) {
        let count = i64::try_from(bucket_count).unwrap_or(i64::MAX);
        let duration = self.bucket_duration.mul(count);
        if self.is_output {
            if self.observation_time.is_null() {
                (self.prediction_time - duration, self.prediction_time)
            } else if self.observation_time - self.prediction_time > duration {
                (self.observation_time - duration, self.observation_time)
            } else {
                (self.prediction_time, self.observation_time)
            }
        } else {
            (self.prediction_time - duration, self.prediction_time)
        }
    }

    /// `ProcessSingleUmaFeature(samples, index, feature)`: computes the tensor
    /// of one feature from the samples, or takes the default values when the
    /// aggregator has no result.
    fn process_single_uma_feature(
        &mut self,
        samples: &[DbEntry],
        index: FeatureIndex,
        feature: &UMAFeature,
    ) {
        // Enum histograms can optionally only accept some of the enum values.
        // An empty list accepts all values.
        let accepted_enum_ids: Vec<i32> = if feature.r#type() == SignalType::HISTOGRAM_ENUM {
            feature.enum_ids.clone()
        } else {
            Vec::new()
        };

        let (start_time, end_time) = self.start_and_end_time(feature.bucket_count());
        let timer = Instant::now();

        // We now have all the data required to process a single feature, so we
        // process it synchronously.
        let result = self.feature_aggregator.process(
            feature.r#type(),
            feature.name_hash(),
            feature.aggregation(),
            feature.bucket_count(),
            &start_time,
            &end_time,
            &self.bucket_duration,
            &accepted_enum_ids,
            samples,
        );

        // If no feature data is available, use the default values instead.
        let tensor: Vec<ProcessedValue> = match result {
            Some(feature_data) => {
                debug_assert_eq!(feature.tensor_length(), feature_data.len() as u64);
                feature_data
                    .iter()
                    .map(|v| ProcessedValue::from_float(*v))
                    .collect()
            }
            None => {
                debug_assert_eq!(feature.tensor_length(), feature.default_values.len() as u64);
                feature
                    .default_values
                    .iter()
                    .map(|v| ProcessedValue::from_float(*v))
                    .collect()
            }
        };
        self.result.insert(index, tensor);

        let elapsed = i64::try_from(timer.elapsed().as_micros()).unwrap_or(i64::MAX);
        stats::record_model_execution_duration_feature_processing(
            self.segment_id,
            TimeDelta::from_micros(elapsed),
        );
    }

    /// Posts the result to the task queue, which is the C++
    /// `PostTask(BindOnce(callback_, result_))`.
    fn post_result(&mut self) {
        let result = std::mem::take(&mut self.result);
        let callback = self.callback.take();
        if let (Some(callback), Some(queue)) = (callback, self.task_queue.as_ref()) {
            let _ = queue.post(move || callback(result));
        }
    }
}

/// `ProcessNextFeature()`: takes the next feature and asks the signal database
/// for its samples. The rest of the processing runs in the callback.
fn process_next_feature(rc: &Rc<RefCell<Inner>>) {
    let mut inner = rc.borrow_mut();

    // Processing of the feature list has completed.
    if inner.uma_features.is_empty() {
        inner.post_result();
        return;
    }

    // Process the feature list.
    let Some((index, data)) = inner.uma_features.pop_first() else {
        inner.post_result();
        return;
    };
    let feature = data.uma_feature_or_default();

    let signal_type = feature.r#type();
    let name_hash = feature.name_hash();
    let (start_time, end_time) = inner.start_and_end_time(feature.bucket_count());
    let database = inner.signal_database();
    let weak = Rc::downgrade(rc);

    // The borrow of the state ends first: the database may run the callback
    // while it is in use.
    drop(inner);
    database.borrow_mut().get_samples(
        signal_type,
        name_hash,
        start_time,
        end_time,
        Box::new(move |samples| {
            if let Some(rc) = weak.upgrade() {
                on_get_samples_for_uma_feature(&rc, index, &feature, end_time, samples);
            }
        }),
    );
}

/// `OnGetSamplesForUmaFeature(index, feature, end_time, samples)`.
fn on_get_samples_for_uma_feature(
    rc: &Rc<RefCell<Inner>>,
    index: FeatureIndex,
    feature: &UMAFeature,
    _end_time: Time,
    samples: Vec<DbEntry>,
) {
    rc.borrow_mut()
        .process_single_uma_feature(&samples, index, feature);
    process_next_feature(rc);
}

/// `ProcessOnGotAllSamples(state, samples)`, with the samples that the signal
/// database holds. The database gives `None` when it holds no samples, which is
/// treated as an empty list.
fn process_on_got_all_samples(rc: &Rc<RefCell<Inner>>, state: &mut dyn UmaProcessorState) {
    let database = rc.borrow().signal_database();
    let mut database = database.borrow_mut();
    let samples: &[DbEntry] = database.get_all_samples().unwrap_or(&[]);

    let mut inner = rc.borrow_mut();
    while !inner.uma_features.is_empty() {
        if state.error() {
            break;
        }
        let Some((index, data)) = inner.uma_features.pop_first() else {
            break;
        };
        let feature = data.uma_feature_or_default();
        inner.process_single_uma_feature(samples, index, &feature);
    }
    inner.post_result();
}

/// `ProcessUsingSqlDatabase(state)`: builds one query per feature and runs
/// them in the UKM database. The result comes in `on_sql_queries_run`.
fn process_using_sql_database(rc: &Rc<RefCell<Inner>>, state: &mut dyn UmaProcessorState) {
    let mut queries = QueryList::new();
    {
        let mut inner = rc.borrow_mut();
        while !inner.uma_features.is_empty() {
            if state.error() {
                break;
            }
            let Some((index, data)) = inner.uma_features.pop_first() else {
                break;
            };
            let feature = data.uma_feature_or_default();
            let (start_time, end_time) = inner.start_and_end_time(feature.bucket_count());

            // Enum histograms can optionally only accept some of the enum
            // values. An empty list accepts all values.
            let accepted_enum_ids: Vec<String> = if feature.r#type() == SignalType::HISTOGRAM_ENUM {
                feature.enum_ids.iter().map(|id| id.to_string()).collect()
            } else {
                Vec::new()
            };

            let default_value = feature.default_values.first().copied().unwrap_or(0.0);
            queries.insert(
                index,
                make_sql_query(
                    feature.r#type(),
                    &inner.profile_id,
                    feature.name_hash(),
                    feature.aggregation(),
                    feature.bucket_count(),
                    start_time,
                    end_time,
                    inner.bucket_duration,
                    &accepted_enum_ids,
                    default_value,
                ),
            );
        }
    }

    let (database, weak) = {
        let inner = rc.borrow();
        let database = inner.ukm_database();
        (database, Rc::downgrade(rc))
    };
    let Some(database) = database else {
        // The C++ CHECKs the database before it gets here.
        on_sql_queries_run(rc, None);
        return;
    };
    database.borrow_mut().run_read_only_queries(
        queries,
        Box::new(move |tensors| {
            if let Some(rc) = weak.upgrade() {
                on_sql_queries_run(&rc, tensors);
            }
        }),
    );
}

/// `OnSqlQueriesRun(tensors)`: stores the tensors and calls the callback
/// directly, as the C++ does.
fn on_sql_queries_run(rc: &Rc<RefCell<Inner>>, tensors: Option<IndexedTensors>) {
    let (callback, result) = {
        let mut inner = rc.borrow_mut();
        if let Some(tensors) = tensors {
            for (index, tensor) in tensors {
                inner.result.insert(index, tensor);
            }
        }
        (inner.callback.take(), std::mem::take(&mut inner.result))
    };
    if let Some(callback) = callback {
        callback(result);
    }
}

/// `MakeSqlQuery`: the SQL query of one UMA feature for its aggregation. The
/// aggregations that the C++ does not implement, and `UNKNOWN`, give an empty
/// query (with no bind values), which the database answers with an error.
#[allow(clippy::too_many_arguments)]
fn make_sql_query(
    signal_type: SignalType,
    profile_id: &str,
    name_hash: u64,
    aggregation: Aggregation,
    bucket_count: u64,
    start_time: Time,
    end_time: Time,
    bucket_duration: TimeDelta,
    accepted_enum_ids: &[String],
    default_value: f32,
) -> CustomSqlQuery {
    let hash = format!("{name_hash:X}");
    let enum_matcher = if accepted_enum_ids.is_empty() {
        String::new()
    } else {
        format!("AND metric_value IN({})", accepted_enum_ids.join(","))
    };
    let mut is_bucketed = false;
    let query: String = match aggregation {
        Aggregation::UNKNOWN => return CustomSqlQuery::default(),
        Aggregation::COUNT => plain_query("COUNT(metric_value)", &hash, &enum_matcher),
        Aggregation::COUNT_BOOLEAN => plain_query("COUNT(metric_value)>0", &hash, &enum_matcher),
        Aggregation::BUCKETED_COUNT => {
            is_bucketed = true;
            bucketed_query(bucket_count, "count_vals", &hash, &enum_matcher)
        }
        Aggregation::BUCKETED_COUNT_BOOLEAN => {
            is_bucketed = true;
            bucketed_query(bucket_count, "count_vals>0", &hash, &enum_matcher)
        }
        Aggregation::BUCKETED_COUNT_BOOLEAN_TRUE_COUNT => {
            is_bucketed = true;
            bucketed_query(bucket_count, "COUNT(count_vals>0)", &hash, &enum_matcher)
        }
        // Not implemented in the C++ either.
        Aggregation::BUCKETED_CUMULATIVE_COUNT => return CustomSqlQuery::default(),
        Aggregation::SUM => plain_query("SUM(metric_value)", &hash, &enum_matcher),
        Aggregation::SUM_BOOLEAN => plain_query("SUM(metric_value)>0", &hash, &enum_matcher),
        Aggregation::BUCKETED_SUM => {
            is_bucketed = true;
            bucketed_query(bucket_count, "sum_vals", &hash, &enum_matcher)
        }
        Aggregation::BUCKETED_SUM_BOOLEAN => {
            is_bucketed = true;
            bucketed_query(bucket_count, "sum_vals>0", &hash, &enum_matcher)
        }
        Aggregation::BUCKETED_SUM_BOOLEAN_TRUE_COUNT => {
            is_bucketed = true;
            bucketed_query(bucket_count, "COUNT(sum_vals>0)", &hash, &enum_matcher)
        }
        // Not implemented in the C++ either.
        Aggregation::BUCKETED_CUMULATIVE_SUM => return CustomSqlQuery::default(),
        // Values that the proto does not name have no query, as UNKNOWN.
        Aggregation::LATEST_OR_DEFAULT => format!(
            "SELECT COALESCE((SELECT metric_value FROM uma_metrics WHERE metric_hash='{hash}' AND profile_id=? AND type=? {enum_matcher}AND event_timestamp BETWEEN ? AND ? ORDER BY event_timestamp DESC,id DESC LIMIT 1),{default_value:.6})"
        ),
        _ => return CustomSqlQuery::default(),
    };

    let mut bind_values: Vec<ProcessedValue> = Vec::new();
    if is_bucketed {
        bind_values.push(ProcessedValue::from(start_time));
        bind_values.push(ProcessedValue::from(bucket_duration.in_micros()));
    }
    bind_values.push(ProcessedValue::from(profile_id));
    bind_values.push(ProcessedValue::from(signal_type.0));
    bind_values.push(ProcessedValue::from(start_time));
    bind_values.push(ProcessedValue::from(end_time));
    CustomSqlQuery { query, bind_values }
}

/// The query of a whole time range: the template `kQueryTemplate`.
fn plain_query(aggregation: &str, hash: &str, enum_matcher: &str) -> String {
    format!(
        "SELECT IFNULL({aggregation},0)FROM uma_metrics WHERE metric_hash='{hash}' AND profile_id=? AND type=? {enum_matcher}AND event_timestamp BETWEEN ? AND ?"
    )
}

/// The query of the buckets: the template `kBucketedQueryTemplate`. The
/// bucket values are the rows `(0),(1)...(N-1)` of the bucket count.
fn bucketed_query(bucket_count: u64, aggregation: &str, hash: &str, enum_matcher: &str) -> String {
    let bucket_values = if bucket_count > 0 {
        (0..bucket_count)
            .map(|i| format!("({i})"))
            .collect::<Vec<_>>()
            .join(",")
    } else {
        String::new()
    };
    format!(
        "WITH all_buckets(bucket)AS(VALUES{bucket_values})SELECT IFNULL({aggregation},0)FROM (SELECT SUM(metric_value) AS sum_vals, COUNT(metric_value) AS count_vals, (event_timestamp-?)/? AS bucket FROM uma_metrics WHERE metric_hash='{hash}' AND profile_id=? AND type=? {enum_matcher}AND event_timestamp BETWEEN ? AND ? GROUP BY bucket)RIGHT JOIN all_buckets USING(bucket)ORDER BY bucket"
    )
}

#[cfg(test)]
mod tests;
