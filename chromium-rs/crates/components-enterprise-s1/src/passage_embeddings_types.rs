// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/passage_embeddings/core/passage_embeddings_types.{h,cc}`.
//!
//! The C++ `Embedder::Job` holds a `base::WeakPtr<Embedder>` and cancels its
//! job in the destructor. Here an [`Embedder`] is held as
//! `Rc<RefCell<dyn Embedder>>`, and the job holds the `Weak` of it.
//!
//! `base::CheckedObserver` and the observer lists are not in `chromium_base`
//! with the same shape, so an observer is an `Rc<RefCell<dyn ...>>` that the
//! provider keeps as a `Weak`.
//!
//! `Embedding::new` checks that the data is not empty with `assert!`, which is
//! the `CHECK` of the C++ constructor.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Weak;

/// `passage_embeddings::kModelInfoMetricName`.
pub const MODEL_INFO_METRIC_NAME: &str = "History.Embeddings.Embedder.ModelInfoStatus";

/// `passage_embeddings::EmbeddingsModelInfoStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum EmbeddingsModelInfoStatus {
    Unknown = 0,
    /// Model info is valid.
    Valid = 1,
    /// Model info is empty.
    Empty = 2,
    /// Model info does not contain model metadata.
    NoMetadata = 3,
    /// Model info has invalid metadata.
    InvalidMetadata = 4,
    /// Model info has invalid additional files.
    InvalidAdditionalFiles = 5,
}

/// `EmbeddingsModelInfoStatus::kMaxValue`.
pub const EMBEDDINGS_MODEL_INFO_STATUS_MAX_VALUE: EmbeddingsModelInfoStatus =
    EmbeddingsModelInfoStatus::InvalidAdditionalFiles;

/// `passage_embeddings::PassagePriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PassagePriority {
    /// Executed as quickly as possible, runs faster and costs more resources.
    UserInitiated = 0,
    /// Executes quickly but possibly at lower cost than `UserInitiated`.
    Urgent = 1,
    /// Execution is deprioritized and runs more slowly but more economically.
    Passive = 2,
    /// Execution may be delayed indefinitely and runs economically.
    Latent = 3,
}

/// `passage_embeddings::ComputeEmbeddingsStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ComputeEmbeddingsStatus {
    /// Embeddings are generated successfully.
    Success = 0,
    /// The model files required for generation are not available.
    ModelUnavailable = 1,
    /// Failure occurred during model execution.
    ExecutionFailure = 2,
    /// The generation request was canceled, either explicitly or due to limits.
    Canceled = 3,
}

/// `ComputeEmbeddingsStatus::kMaxValue`.
pub const COMPUTE_EMBEDDINGS_STATUS_MAX_VALUE: ComputeEmbeddingsStatus =
    ComputeEmbeddingsStatus::Canceled;

/// `passage_embeddings::EmbedderMetadata`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmbedderMetadata {
    pub model_version: i64,
    pub output_size: usize,
    /// The size of the input window expected by the model, in tokens.
    pub input_window_size: u32,
    pub search_score_threshold: Option<f64>,
}

impl EmbedderMetadata {
    /// `EmbedderMetadata(model_version, output_size, input_window_size,
    /// search_score_threshold)`. The first three must be strictly positive.
    pub fn new(
        model_version: i64,
        output_size: usize,
        input_window_size: u32,
        search_score_threshold: Option<f64>,
    ) -> Self {
        debug_assert!(model_version > 0);
        debug_assert!(output_size > 0);
        debug_assert!(input_window_size > 0);
        Self {
            model_version,
            output_size,
            input_window_size,
            search_score_threshold,
        }
    }
}

/// `passage_embeddings::EmbedderMetadataObserver`.
pub trait EmbedderMetadataObserver {
    /// Called when the embedder metadata is updated.
    fn embedder_metadata_updated(&mut self, metadata: EmbedderMetadata);
}

/// `passage_embeddings::EmbedderMetadataProvider`.
pub trait EmbedderMetadataProvider {
    /// Subscribes `observer`. Notifies at once when the metadata is ready.
    fn add_observer(&mut self, observer: Weak<RefCell<dyn EmbedderMetadataObserver>>);

    /// Unsubscribes `observer`. Observers are compared by identity.
    fn remove_observer(&mut self, observer: &Weak<RefCell<dyn EmbedderMetadataObserver>>);
}

/// `passage_embeddings::Embedding`: a vector of unit length.
#[derive(Clone, Debug, PartialEq)]
pub struct Embedding {
    data: Vec<f32>,
}

impl Embedding {
    /// `Embedding(std::vector<float> data)`. The data must not be empty, and
    /// must have unit length, which is only checked in debug builds.
    ///
    /// # Panics
    ///
    /// Panics if `data` is empty, as the C++ `CHECK` does.
    pub fn new(data: Vec<f32>) -> Self {
        assert!(!data.is_empty(), "embedding data must not be empty");
        debug_assert!((get_magnitude(&data) - 1.0f32).abs() < 0.0001f32);
        Self { data }
    }

    /// `ScoreWith(other_embedding)`: the dot product. Both embeddings have the
    /// same length, which is checked in debug builds. The sum is over the
    /// length of `self`, and stops early if `other` is shorter.
    pub fn score_with(&self, other_embedding: &Embedding) -> f32 {
        debug_assert_eq!(self.data.len(), other_embedding.data.len());
        let mut embedding_score = 0.0f32;
        for (a, b) in self.data.iter().zip(other_embedding.data.iter()) {
            embedding_score += a * b;
        }
        embedding_score
    }

    /// `Normalize(data)`: scales the vector to unit length. `None` if the
    /// magnitude is not finite or not above `f32::EPSILON`.
    pub fn normalize(mut data: Vec<f32>) -> Option<Vec<f32>> {
        let magnitude = get_magnitude(&data);
        if !magnitude.is_finite() || magnitude <= f32::EPSILON {
            return None;
        }
        for v in &mut data {
            *v /= magnitude;
        }
        Some(data)
    }

    /// `GetData()`.
    pub fn get_data(&self) -> &[f32] {
        &self.data
    }
}

/// `GetMagnitude(data)`: the square root of the sum of squares, in `f32`, summed
/// in order.
fn get_magnitude(data: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    for s in data {
        sum += s * s;
    }
    sum.sqrt()
}

/// `Embedder::ComputePassagesEmbeddingsCallback`: the passages, the
/// embeddings, the job id and the status.
pub type ComputePassagesEmbeddingsCallback =
    Box<dyn FnOnce(Vec<String>, Vec<Embedding>, u64, ComputeEmbeddingsStatus)>;

/// `Embedder`. `Rc<RefCell<dyn Embedder>>` is how an embedder is shared with
/// its jobs.
pub trait Embedder {
    /// `ComputePassagesEmbeddings`. Computes embeddings for each passage, and
    /// calls `callback` when done. On success the callback gets the same
    /// number of passages and embeddings, in the same order. Otherwise it gets
    /// the passages and no embeddings.
    #[must_use]
    fn compute_passages_embeddings(
        &mut self,
        priority: PassagePriority,
        passages: Vec<String>,
        callback: ComputePassagesEmbeddingsCallback,
    ) -> Job;

    /// `GetWeakPtr()`: the weak handle that jobs hold.
    fn get_weak_ptr(&self) -> Weak<RefCell<dyn Embedder>>;

    /// `ReprioritizeJobs(priority, job_ids)`: updates the pending jobs.
    fn reprioritize_jobs(&mut self, priority: PassagePriority, job_ids: &BTreeSet<u64>);

    /// `TryCancel(job_id)`, which is protected in C++ and called by [`Job`]. If
    /// it returns true, the job's callback runs once, later, with
    /// `ComputeEmbeddingsStatus::Canceled` and no embeddings. It returns false
    /// if the job is unknown, has finished or was already canceled.
    fn try_cancel(&mut self, job_id: u64) -> bool;
}

/// `Embedder::Job`: a move-only handle for an embeddings job. Dropping it
/// cancels the job if it has not completed.
#[derive(Debug)]
pub struct Job {
    embedder: Weak<RefCell<dyn Embedder>>,
    id: u64,
}

impl Job {
    /// `Job(WeakPtr<Embedder> embedder, uint64_t job_id)`. `job_id` is not 0.
    pub fn new(embedder: Weak<RefCell<dyn Embedder>>, job_id: u64) -> Self {
        debug_assert_ne!(job_id, 0);
        Self {
            embedder,
            id: job_id,
        }
    }

    /// `Reprioritize(priority)`.
    ///
    /// # Panics
    ///
    /// Panics if the embedder has been dropped, as the C++ `CHECK` does.
    pub fn reprioritize(&self, priority: PassagePriority) {
        debug_assert_ne!(self.id, 0);
        let embedder = self.embedder.upgrade();
        assert!(embedder.is_some(), "job handle outlived its embedder");
        if let Some(embedder) = embedder {
            embedder
                .borrow_mut()
                .reprioritize_jobs(priority, &BTreeSet::from([self.id]));
        }
    }

    /// `id()`.
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Drop for Job {
    /// Cancels the job unless it has already completed. A job of id 0 is
    /// empty, which happens to no handle made by [`Job::new`].
    ///
    /// # Panics
    ///
    /// Panics if the embedder has been dropped while the job is still open,
    /// as the C++ `CHECK` does.
    fn drop(&mut self) {
        if self.id != 0 {
            let embedder = self.embedder.upgrade();
            assert!(embedder.is_some(), "job handle outlived its embedder");
            if let Some(embedder) = embedder {
                embedder.borrow_mut().try_cancel(self.id);
            }
        }
    }
}

/// `Embedder::JobIdComparator`: orders jobs by id, and compares a job with a
/// bare id.
#[derive(Clone, Copy, Debug, Default)]
pub struct JobIdComparator;

impl JobIdComparator {
    /// `operator()(const Job& a, const Job& b)`.
    pub fn compare(a: &Job, b: &Job) -> Ordering {
        a.id.cmp(&b.id)
    }

    /// `operator()(const Job& a, uint64_t b)`.
    pub fn compare_job_to_id(a: &Job, b: u64) -> Ordering {
        a.id.cmp(&b)
    }

    /// `operator()(uint64_t a, const Job& b)`.
    pub fn compare_id_to_job(a: u64, b: &Job) -> Ordering {
        a.cmp(&b.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn enum_values_and_max() {
        assert_eq!(EmbeddingsModelInfoStatus::Unknown as i32, 0);
        assert_eq!(EMBEDDINGS_MODEL_INFO_STATUS_MAX_VALUE as i32, 5);
        assert_eq!(PassagePriority::Latent as i32, 3);
        assert_eq!(
            COMPUTE_EMBEDDINGS_STATUS_MAX_VALUE,
            ComputeEmbeddingsStatus::Canceled
        );
        assert_eq!(
            MODEL_INFO_METRIC_NAME,
            "History.Embeddings.Embedder.ModelInfoStatus"
        );
    }

    #[test]
    fn normalize_gives_unit_length() {
        let normalized = Embedding::normalize(vec![3.0, 4.0]).unwrap_or_default();
        assert_eq!(normalized, vec![0.6, 0.8]);
    }

    #[test]
    fn normalize_refuses_zero_and_non_finite() {
        assert_eq!(Embedding::normalize(vec![0.0, 0.0]), None);
        assert_eq!(Embedding::normalize(vec![f32::NAN, 1.0]), None);
        assert_eq!(Embedding::normalize(vec![f32::INFINITY]), None);
    }

    #[test]
    fn score_is_the_dot_product() {
        let a = Embedding::new(vec![1.0, 0.0]);
        let b = Embedding::new(vec![0.0, 1.0]);
        assert_eq!(a.score_with(&a), 1.0);
        assert_eq!(a.score_with(&b), 0.0);
    }

    #[test]
    fn metadata_keeps_its_fields() {
        let metadata = EmbedderMetadata::new(7, 128, 512, Some(0.5));
        assert_eq!(metadata.model_version, 7);
        assert_eq!(metadata.output_size, 128);
        assert_eq!(metadata.input_window_size, 512);
        assert_eq!(metadata.search_score_threshold, Some(0.5));
    }

    /// A fake embedder that records cancellations and does nothing else.
    struct FakeEmbedder {
        canceled: Vec<u64>,
        reprioritized: Vec<(PassagePriority, Vec<u64>)>,
        next_id: u64,
        self_ref: Weak<RefCell<dyn Embedder>>,
    }

    impl Embedder for FakeEmbedder {
        fn compute_passages_embeddings(
            &mut self,
            _priority: PassagePriority,
            _passages: Vec<String>,
            _callback: ComputePassagesEmbeddingsCallback,
        ) -> Job {
            self.next_id += 1;
            Job::new(self.get_weak_ptr(), self.next_id)
        }

        fn get_weak_ptr(&self) -> Weak<RefCell<dyn Embedder>> {
            self.self_ref.clone()
        }

        fn reprioritize_jobs(&mut self, priority: PassagePriority, job_ids: &BTreeSet<u64>) {
            self.reprioritized
                .push((priority, job_ids.iter().copied().collect()));
        }

        fn try_cancel(&mut self, job_id: u64) -> bool {
            self.canceled.push(job_id);
            true
        }
    }

    fn new_fake() -> Rc<RefCell<FakeEmbedder>> {
        let fake = Rc::new(RefCell::new(FakeEmbedder {
            canceled: Vec::new(),
            reprioritized: Vec::new(),
            next_id: 0,
            self_ref: Weak::<RefCell<FakeEmbedder>>::new(),
        }));
        let dyn_fake: Rc<RefCell<dyn Embedder>> = fake.clone();
        fake.borrow_mut().self_ref = Rc::downgrade(&dyn_fake);
        fake
    }

    #[test]
    fn dropping_an_open_job_cancels_it() {
        let fake = new_fake();
        let dyn_fake: Rc<RefCell<dyn Embedder>> = fake.clone();
        let job = dyn_fake.borrow_mut().compute_passages_embeddings(
            PassagePriority::Urgent,
            vec!["passage".to_owned()],
            Box::new(|_, _, _, _| {}),
        );
        assert_eq!(job.id(), 1);
        drop(job);
        assert_eq!(fake.borrow().canceled, vec![1]);
    }

    #[test]
    fn reprioritize_passes_the_job_id() {
        let fake = new_fake();
        let dyn_fake: Rc<RefCell<dyn Embedder>> = fake.clone();
        let job = dyn_fake.borrow_mut().compute_passages_embeddings(
            PassagePriority::Passive,
            Vec::new(),
            Box::new(|_, _, _, _| {}),
        );
        job.reprioritize(PassagePriority::UserInitiated);
        assert_eq!(
            fake.borrow().reprioritized,
            vec![(PassagePriority::UserInitiated, vec![1])]
        );
    }

    #[test]
    fn job_id_comparator_orders_by_id() {
        let fake = new_fake();
        let dyn_fake: Rc<RefCell<dyn Embedder>> = fake.clone();
        let first = dyn_fake.borrow_mut().compute_passages_embeddings(
            PassagePriority::Latent,
            Vec::new(),
            Box::new(|_, _, _, _| {}),
        );
        let second = dyn_fake.borrow_mut().compute_passages_embeddings(
            PassagePriority::Latent,
            Vec::new(),
            Box::new(|_, _, _, _| {}),
        );
        assert_eq!(JobIdComparator::compare(&first, &second), Ordering::Less);
        assert_eq!(
            JobIdComparator::compare_job_to_id(&second, 1),
            Ordering::Greater
        );
        assert_eq!(
            JobIdComparator::compare_id_to_job(2, &first),
            Ordering::Greater
        );
    }
}
