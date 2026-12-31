// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/ml_model_manager_impl.cc`.
//!
//! The manager keeps one served model per model type. `set_model` loads a new
//! model file, and a later load of the same type makes earlier loads stale.
//!
//! The C++ reads the file on the thread pool and replies on the sequence. Here
//! the read is a task of [`MlModelManagerImpl::task_queue`], and its reply is a
//! second task of the same queue. The owner of the manager runs that queue, as
//! the sequence does.
//!
//! The TFLite runtime (`tflite::FlatBufferModel`) has no crate here, so the two
//! parts of `ReadModelContents` that need it are traits:
//! - [`ModelFile`] stands for `base::File`, as far as the read uses it.
//! - [`FlatBufferBuilder`] stands for `tflite::FlatBufferModel::
//!   VerifyAndBuildFromBuffer`, and its `Model` is whatever the caller builds.
//!
//! Differences from the C++:
//! - `MlModelHandle` has no methods in `services-network-s4`, so the typed
//!   model is read with [`MlModelHandleImpl::get`] on the concrete handle, and
//!   not through the trait.
//! - `ModelFileLoader` is the caller's form of `ReadModelContents` for the
//!   `ReadOnlyFile` of the mojom call.
//! - `BindReceiver` takes an `Rc<Self>`, because the target of the mojom receiver
//!   holds a `Weak` to the manager.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::mojo::public::mojom::base::file::ReadOnlyFile;
use chromium_mojom::services::audio::public::mojom::ml_model_manager::{
    MlModelManager as MojomMlModelManager, MlModelType,
};
use services_network_s4::ml_model_manager::{MlModelHandle, MlModelManager};

/// `base::File`, as far as `ReadModelContents` uses it.
pub trait ModelFile {
    /// `IsValid()`.
    fn is_valid(&self) -> bool;
    /// `GetLength()`: the size in bytes, or a negative value on error.
    fn get_length(&self) -> i64;
    /// `ReadAndCheck(offset, buffer)`: fills all of `buffer`, or returns false.
    fn read_and_check(&self, offset: i64, buffer: &mut [u8]) -> bool;
}

/// `tflite::FlatBufferModel::VerifyAndBuildFromBuffer`: builds the model from
/// the bytes of a file, or refuses them.
pub trait FlatBufferBuilder {
    /// The built model. It is kept by the handle, which is shared between
    /// threads.
    type Model: Send + Sync + 'static;

    /// Returns the model, or `None` when the buffer is not a valid model.
    fn verify_and_build_from_buffer(&self, buffer: &[u8]) -> Option<Self::Model>;
}

/// `MlModelHandleImpl`: the model together with the buffer that it was built
/// from, which must outlive it.
pub struct MlModelHandleImpl<M> {
    /// `model_buffer_`.
    model_buffer: Vec<u8>,
    /// `model_`.
    model: M,
}

impl<M> MlModelHandleImpl<M> {
    /// `MlModelHandleImpl(model_buffer, model)`. The model is always present,
    /// so the C++ `CHECK(model_)` has nothing to check here.
    pub fn new(model_buffer: Vec<u8>, model: M) -> Self {
        Self {
            model_buffer,
            model,
        }
    }

    /// `Get()`: the built model.
    pub fn get(&self) -> &M {
        &self.model
    }

    /// The bytes that the model was built from.
    pub fn model_buffer(&self) -> &[u8] {
        &self.model_buffer
    }
}

impl<M: Send + Sync> MlModelHandle for MlModelHandleImpl<M> {}

/// `ReadModelContents(model_file)`: reads the whole file and builds the model
/// from it. Returns `None` when the file is invalid, empty, unreadable, or not
/// a valid model.
pub fn read_model_contents<F: ModelFile + ?Sized, B: FlatBufferBuilder>(
    model_file: &F,
    builder: &B,
) -> Option<Arc<MlModelHandleImpl<B::Model>>> {
    if !model_file.is_valid() {
        return None;
    }
    let length = model_file.get_length();
    if length <= 0 {
        return None;
    }
    let mut buffer = vec![0u8; usize::try_from(length).ok()?];
    if !model_file.read_and_check(0, &mut buffer) {
        return None;
    }
    let model = builder.verify_and_build_from_buffer(&buffer)?;
    Some(Arc::new(MlModelHandleImpl::new(buffer, model)))
}

/// Reads a model file and builds the handle. Returns `None` when the file is
/// invalid, empty, unreadable, or not a valid model. A caller wraps
/// `ReadOnlyFile` in a [`ModelFile`] and calls [`read_model_contents`].
pub trait ModelFileLoader {
    /// Loads the model that `file` holds.
    fn load(&self, file: ReadOnlyFile) -> Option<Arc<dyn MlModelHandle>>;
}

/// `MlModelManagerImpl::ServedModel`: the model being served for one type.
#[derive(Default)]
struct ServedModel {
    /// The model currently being served, if available.
    model: Option<Arc<dyn MlModelHandle>>,
    /// Bumped by each `set_model`. A load that is older than the current number
    /// is stale: that is `InvalidateWeakPtrs()`.
    generation: u64,
    /// The loads of the current generation that are still pending: that is
    /// `HasWeakPtrs()`.
    pending: usize,
}

impl ServedModel {
    /// `ServedModel::Set`. A failed load keeps the model that is served.
    fn set(&mut self, loaded_model: Option<Arc<dyn MlModelHandle>>) {
        if let Some(loaded_model) = loaded_model {
            self.model = Some(loaded_model);
        }
    }
}

/// `audio::MlModelManagerImpl`.
pub struct MlModelManagerImpl {
    /// `models_`, keyed by the mojom model type value.
    models: RefCell<HashMap<i32, Rc<RefCell<ServedModel>>>>,
    /// The loader of the model files.
    loader: Rc<dyn ModelFileLoader>,
    /// The queue of the file reads and their replies.
    queue: TaskQueue,
    /// `receiver_`. Set by `bind_receiver`.
    receiver: RefCell<Option<Receiver<dyn MojomMlModelManager>>>,
}

impl MlModelManagerImpl {
    /// `MlModelManagerImpl()`.
    pub fn new(loader: Box<dyn ModelFileLoader>) -> Self {
        Self {
            models: RefCell::new(HashMap::new()),
            loader: Rc::from(loader),
            queue: TaskQueue::default(),
            receiver: RefCell::new(None),
        }
    }

    /// The queue on which the file reads and their replies run. The owner runs
    /// it, as the sequence of the C++ runs its replies.
    pub fn task_queue(&self) -> &TaskQueue {
        &self.queue
    }

    /// `BindReceiver(receiver)`. Returns false, and binds nothing, when a
    /// receiver is already bound. The C++ `CHECK` crashes in that case.
    pub fn bind_receiver(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn MojomMlModelManager>,
    ) -> bool {
        if self.receiver.borrow().is_some() {
            return false;
        }
        let target: Rc<dyn MojomMlModelManager> = Rc::new(ReceiverTarget(Rc::downgrade(self)));
        *self.receiver.borrow_mut() = Some(receiver.bind(target));
        true
    }

    /// `HasPendingTasksForTesting()`: whether a file read or its reply is still
    /// queued for a served model type.
    pub fn has_pending_tasks_for_testing(&self) -> bool {
        self.models
            .borrow()
            .values()
            .any(|served| served.borrow().pending > 0)
    }

    /// The entry of `model_type`, created when it is missing.
    fn served(&self, model_type: MlModelType) -> Rc<RefCell<ServedModel>> {
        let mut models = self.models.borrow_mut();
        Rc::clone(models.entry(model_type as i32).or_default())
    }
}

/// The target of `receiver_`. It passes the calls on to the manager, and does
/// not keep it: the manager owns its receiver.
struct ReceiverTarget(Weak<MlModelManagerImpl>);

impl MojomMlModelManager for ReceiverTarget {
    fn set_model(&self, model_type: MlModelType, tflite_file: ReadOnlyFile) {
        if let Some(manager) = self.0.upgrade() {
            manager.set_model(model_type, tflite_file);
        }
    }

    fn stop_serving_model(&self, model_type: MlModelType) {
        if let Some(manager) = self.0.upgrade() {
            manager.stop_serving_model(model_type);
        }
    }
}

impl MojomMlModelManager for MlModelManagerImpl {
    /// `SetModel(model_type, tflite_file)`. Queues the read of the file, and
    /// the reply that serves the model. The reply does nothing when a later
    /// `set_model` or a `stop_serving_model` came first. A failed load keeps the
    /// model that is served.
    fn set_model(&self, model_type: MlModelType, tflite_file: ReadOnlyFile) {
        let served = self.served(model_type);
        // Stop loading any older models: they are soon replaced with this new
        // file, and we don't want races due to different file operation
        // durations.
        let generation = {
            let mut served = served.borrow_mut();
            served.generation += 1;
            served.pending = 1;
            served.generation
        };
        let weak: Weak<RefCell<ServedModel>> = Rc::downgrade(&served);
        let loader = Rc::clone(&self.loader);
        let queue = self.queue.clone();
        self.queue.post(move || {
            let loaded = loader.load(tflite_file);
            // The reply, which holds only a `Weak` of the entry.
            queue.post(move || {
                let Some(served) = weak.upgrade() else {
                    return;
                };
                let mut served = served.borrow_mut();
                if served.generation != generation {
                    return;
                }
                served.pending = served.pending.saturating_sub(1);
                served.set(loaded);
            });
        });
    }

    /// `StopServingModel(model_type)`. Removes the entry, so that the loads
    /// that are still queued for it do nothing.
    fn stop_serving_model(&self, model_type: MlModelType) {
        self.models.borrow_mut().remove(&(model_type as i32));
    }
}

impl MlModelManager for MlModelManagerImpl {
    /// `GetModel(model_type)`: `None` when no model is served for the type.
    fn GetModel(&self, model_type: MlModelType) -> Option<Arc<dyn MlModelHandle>> {
        let served = self.models.borrow().get(&(model_type as i32))?.clone();
        let model = served.borrow().model.clone();
        model
    }

    /// `InvalidateModel(model_type, failing_model)`. Clears the served model
    /// when it is `failing_model`. The entry is kept, so that the loads that are
    /// in flight still replace the model.
    fn InvalidateModel(
        &self,
        model_type: MlModelType,
        failing_model: Option<Arc<dyn MlModelHandle>>,
    ) {
        let Some(failing_model) = failing_model else {
            return;
        };
        let Some(served) = self.models.borrow().get(&(model_type as i32)).cloned() else {
            return;
        };
        let mut served = served.borrow_mut();
        let is_served = served
            .model
            .as_ref()
            .is_some_and(|model| Arc::ptr_eq(model, &failing_model));
        if is_served {
            served.model = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    use chromium_mojom::bindings::Handle;

    use super::*;

    /// Both model types, as the parameterized suite of the C++ runs them.
    const MODEL_TYPES: [MlModelType; 2] = [
        MlModelType::kResidualEchoEstimation,
        MlModelType::kVoiceIsolationDenoiser,
    ];

    /// The marker that starts a valid model. The rest of the buffer is the
    /// description, which is what the C++ tests read back.
    const MODEL_MARKER: &[u8] = b"TFL3";

    /// The model of the fake builder: its description.
    struct FakeModel {
        description: String,
    }

    /// `base::File` of an in-memory file.
    struct FakeFile(Vec<u8>);

    impl ModelFile for FakeFile {
        fn is_valid(&self) -> bool {
            true
        }

        fn get_length(&self) -> i64 {
            i64::try_from(self.0.len()).unwrap_or(i64::MAX)
        }

        fn read_and_check(&self, offset: i64, buffer: &mut [u8]) -> bool {
            let Ok(offset) = usize::try_from(offset) else {
                return false;
            };
            match self.0.get(offset..offset + buffer.len()) {
                Some(bytes) => {
                    buffer.copy_from_slice(bytes);
                    true
                }
                None => false,
            }
        }
    }

    /// Builds a model from a buffer that starts with the marker.
    struct FakeBuilder;

    impl FlatBufferBuilder for FakeBuilder {
        type Model = FakeModel;

        fn verify_and_build_from_buffer(&self, buffer: &[u8]) -> Option<FakeModel> {
            let description = buffer.strip_prefix(MODEL_MARKER)?;
            Some(FakeModel {
                description: String::from_utf8(description.to_vec()).ok()?,
            })
        }
    }

    /// The files by their handle, and the handles that were built with their
    /// description.
    #[derive(Default)]
    struct LoaderState {
        files: RefCell<HashMap<u64, Vec<u8>>>,
        built: RefCell<Vec<(Arc<dyn MlModelHandle>, String)>>,
    }

    struct FakeLoader(Rc<LoaderState>);

    impl ModelFileLoader for FakeLoader {
        fn load(&self, file: ReadOnlyFile) -> Option<Arc<dyn MlModelHandle>> {
            let bytes = self.0.files.borrow().get(&file.fd.0).cloned()?;
            let built = read_model_contents(&FakeFile(bytes), &FakeBuilder)?;
            let description = built.get().description.clone();
            let handle: Arc<dyn MlModelHandle> = built;
            self.0
                .built
                .borrow_mut()
                .push((Arc::clone(&handle), description));
            Some(handle)
        }
    }

    /// A handle that was not made by the manager.
    struct FakeHandle;

    impl MlModelHandle for FakeHandle {}

    struct Fixture {
        state: Rc<LoaderState>,
        manager: MlModelManagerImpl,
    }

    impl Fixture {
        fn new() -> Self {
            let state = Rc::new(LoaderState::default());
            let manager = MlModelManagerImpl::new(Box::new(FakeLoader(Rc::clone(&state))));
            Self { state, manager }
        }

        /// A file with `bytes`, as a `ReadOnlyFile`.
        fn file(&self, bytes: &[u8]) -> ReadOnlyFile {
            let mut files = self.state.files.borrow_mut();
            let fd = u64::try_from(files.len()).unwrap_or(u64::MAX) + 1;
            files.insert(fd, bytes.to_vec());
            ReadOnlyFile {
                fd: Handle(fd),
                r#async: false,
            }
        }

        /// A valid model file with `name` as its description.
        fn model_file(&self, name: &str) -> ReadOnlyFile {
            let mut bytes = MODEL_MARKER.to_vec();
            bytes.extend_from_slice(name.as_bytes());
            self.file(&bytes)
        }

        /// `RunUntilTasksFinishOrTimeOut()`: runs the queued loads and replies.
        fn run_until_tasks_finish(&self) {
            self.manager.task_queue().run_until_idle();
            assert!(!self.manager.has_pending_tasks_for_testing());
        }

        fn set(&self, model_type: MlModelType, file: ReadOnlyFile) {
            self.manager.set_model(model_type, file);
        }

        fn get(&self, model_type: MlModelType) -> Option<Arc<dyn MlModelHandle>> {
            self.manager.GetModel(model_type)
        }

        /// The description of a model that the loader built.
        fn description(&self, handle: &Arc<dyn MlModelHandle>) -> String {
            self.state
                .built
                .borrow()
                .iter()
                .find(|(built, _)| Arc::ptr_eq(built, handle))
                .map(|(_, description)| description.clone())
                .expect("a model that the loader built")
        }
    }

    #[test]
    fn set_get_returns_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();

            let handle = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle), "model.tflite");
        }
    }

    #[test]
    fn set_get_get_returns_same_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();

            let handle1 = fixture.get(model_type).expect("a model");
            let handle2 = fixture.get(model_type).expect("a model");
            assert!(Arc::ptr_eq(&handle1, &handle2));
            assert_eq!(fixture.description(&handle2), "model.tflite");
        }
    }

    #[test]
    fn set_set_get_returns_second_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file1 = fixture.model_file("model1.tflite");
            let file2 = fixture.model_file("model2.tflite");
            fixture.set(model_type, file1);
            fixture.set(model_type, file2);
            fixture.run_until_tasks_finish();

            // The second model replaces the first model.
            let handle = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle), "model2.tflite");
        }
    }

    #[test]
    fn set_get_set_get_returns_second_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file1 = fixture.model_file("model1.tflite");
            let file2 = fixture.model_file("model2.tflite");
            fixture.set(model_type, file1);
            fixture.run_until_tasks_finish();
            let handle1 = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle1), "model1.tflite");

            fixture.set(model_type, file2);
            fixture.run_until_tasks_finish();

            // The second model is served to new clients.
            let handle2 = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle2), "model2.tflite");
        }
    }

    #[test]
    fn stop_set_get_returns_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            fixture.manager.stop_serving_model(model_type);
            fixture.run_until_tasks_finish();
            assert!(fixture.get(model_type).is_none());

            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();

            // The model is loaded, since the stop came before any model was served.
            let handle = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle), "model.tflite");
        }
    }

    #[test]
    fn set_get_stop_get_returns_null() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();
            let handle = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle), "model.tflite");

            fixture.manager.stop_serving_model(model_type);
            fixture.run_until_tasks_finish();

            // No model is served after the stop, but the handle is still valid.
            assert!(fixture.get(model_type).is_none());
            assert_eq!(fixture.description(&handle), "model.tflite");
        }
    }

    #[test]
    fn set_get_stop_set_get_returns_second_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file1 = fixture.model_file("model1.tflite");
            let file2 = fixture.model_file("model2.tflite");
            fixture.set(model_type, file1);
            fixture.run_until_tasks_finish();
            assert!(fixture.get(model_type).is_some());

            fixture.manager.stop_serving_model(model_type);
            fixture.set(model_type, file2);
            fixture.run_until_tasks_finish();

            // The second model, set after the stop, is served.
            let handle = fixture.get(model_type).expect("a model");
            assert_eq!(fixture.description(&handle), "model2.tflite");
        }
    }

    #[test]
    fn set_get_with_invalid_model_returns_null() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.file(b"bogus model data");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();

            // An invalid model is not served.
            assert!(fixture.get(model_type).is_none());
        }
    }

    /// `InvalidateModel` with the served handle clears it at once.
    #[test]
    fn invalidate_model_matching_handle_clears_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();
            let handle = fixture.get(model_type).expect("a model");

            fixture.manager.InvalidateModel(model_type, Some(handle));
            assert!(fixture.get(model_type).is_none());
        }
    }

    /// A stale handle does not clear the newer model.
    #[test]
    fn invalidate_model_mismatched_handle_does_not_clear() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file1 = fixture.model_file("model1.tflite");
            let file2 = fixture.model_file("model2.tflite");
            fixture.set(model_type, file1);
            fixture.run_until_tasks_finish();
            let handle1 = fixture.get(model_type).expect("a model");
            fixture.set(model_type, file2);
            fixture.run_until_tasks_finish();
            let handle2 = fixture.get(model_type).expect("a model");
            assert!(!Arc::ptr_eq(&handle1, &handle2));

            // Invalidating with the stale handle does nothing.
            fixture.manager.InvalidateModel(model_type, Some(handle1));
            let served = fixture.get(model_type).expect("a model");
            assert!(Arc::ptr_eq(&served, &handle2));
        }
    }

    /// A null handle is ignored.
    #[test]
    fn invalidate_null_model_does_nothing() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();
            let handle = fixture.get(model_type).expect("a model");

            fixture.manager.InvalidateModel(model_type, None);
            let served = fixture.get(model_type).expect("a model");
            assert!(Arc::ptr_eq(&served, &handle));
        }
    }

    /// Invalidating the served model clears it at once, and the load that is
    /// in flight still serves the new model.
    #[test]
    fn invalidate_model_during_in_flight_set_model_preserves_new_model() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file1 = fixture.model_file("model1.tflite");
            let file2 = fixture.model_file("model2.tflite");
            fixture.set(model_type, file1);
            fixture.run_until_tasks_finish();
            let handle1 = fixture.get(model_type).expect("a model");

            // Queue model 2, but do not run the queue yet.
            fixture.set(model_type, file2);
            fixture
                .manager
                .InvalidateModel(model_type, Some(handle1.clone()));

            // Model 1 is cleared at once.
            assert!(fixture.get(model_type).is_none());

            // Model 2 was not cancelled and is now served.
            fixture.run_until_tasks_finish();
            let handle2 = fixture.get(model_type).expect("a model");
            assert!(!Arc::ptr_eq(&handle1, &handle2));
            assert_eq!(fixture.description(&handle2), "model2.tflite");
        }
    }

    /// Invalidating a type that was never set is a no-op.
    #[test]
    fn invalidate_unset_model_does_nothing() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let unmanaged: Arc<dyn MlModelHandle> = Arc::new(FakeHandle);
            fixture.manager.InvalidateModel(model_type, Some(unmanaged));
            assert!(fixture.get(model_type).is_none());
        }
    }

    /// Invalidating twice with the same handle is harmless.
    #[test]
    fn double_invalidation_is_idempotent() {
        for model_type in MODEL_TYPES {
            let fixture = Fixture::new();
            let file = fixture.model_file("model.tflite");
            fixture.set(model_type, file);
            fixture.run_until_tasks_finish();
            let handle = fixture.get(model_type).expect("a model");

            fixture
                .manager
                .InvalidateModel(model_type, Some(handle.clone()));
            assert!(fixture.get(model_type).is_none());
            fixture.manager.InvalidateModel(model_type, Some(handle));
            assert!(fixture.get(model_type).is_none());
        }
    }

    #[test]
    fn bound_receiver_passes_calls_on_and_does_not_keep_the_manager() {
        let fixture = Fixture::new();
        let file = fixture.model_file("model.tflite");
        let state = Rc::clone(&fixture.state);
        let manager = Rc::new(MlModelManagerImpl::new(Box::new(FakeLoader(state))));
        let pipe_queue = TaskQueue::default();
        let (remote, receiver) =
            chromium_mojom::bindings::pipe::<dyn MojomMlModelManager>(&pipe_queue);
        let remote = remote.bind();
        assert!(manager.bind_receiver(receiver));

        let model_type = MlModelType::kResidualEchoEstimation;
        remote.call(move |target| target.set_model(model_type, file));
        pipe_queue.run_until_idle();
        manager.task_queue().run_until_idle();
        assert!(manager.GetModel(model_type).is_some());

        remote.call(move |target| target.stop_serving_model(model_type));
        pipe_queue.run_until_idle();
        assert!(manager.GetModel(model_type).is_none());

        // The receiver does not own the manager, so the manager is released, and
        // the pipe is closed with it.
        let weak = Rc::downgrade(&manager);
        let disconnected = Rc::new(std::cell::Cell::new(false));
        let seen = Rc::clone(&disconnected);
        remote.set_disconnect_handler(move || seen.set(true));
        drop(manager);
        assert!(weak.upgrade().is_none());
        pipe_queue.run_until_idle();
        assert!(disconnected.get());
    }
}
