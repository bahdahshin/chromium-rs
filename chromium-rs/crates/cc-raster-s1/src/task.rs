// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/task.h` and `cc/raster/task.cc`.
//!
//! C++ `Task` is a base class with virtual `RunOnWorkerThread`. Here it is the
//! trait [`Task`], which every task type implements. The data that the base
//! class holds is in [`TaskBase`], which the implementation returns from
//! [`Task::task_base`]. Tasks are shared with `Arc`, because the worker thread
//! runs them and the origin thread reads their state.

use std::fmt;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// `cc::Task::Vector`.
pub type TaskVector = Vec<Arc<dyn Task>>;

/// `cc::Task`: a unit of raster work that a task graph runs.
///
/// `run_on_worker_thread` may be called on any thread, so implementations are
/// responsible for their own locking.
pub trait Task: Send + Sync {
    /// The state that every task holds (the C++ base class).
    fn task_base(&self) -> &TaskBase;

    /// Runs the task. Called on a worker thread.
    fn run_on_worker_thread(&self);

    /// `Task::state()`. The state is changed only by the work queue, which
    /// decides the life cycle of a task, or by tests.
    fn state(&self) -> &TaskState {
        self.task_base().state()
    }

    /// `Task::set_frame_number()`.
    fn set_frame_number(&self, frame_number: i64) {
        self.task_base().set_frame_number(frame_number);
    }

    /// `Task::frame_number()`.
    fn frame_number(&self) -> i64 {
        self.task_base().frame_number()
    }

    /// `Task::trace_task_id()`: a unique flow id for the task.
    fn trace_task_id(&self) -> u64 {
        self.task_base().trace_task_id()
    }
}

/// The data of the C++ `Task` base class: the state, the frame number and the
/// trace id.
#[derive(Debug)]
pub struct TaskBase {
    state: TaskState,
    /// `frame_number_` of C++ `Task`. It is changed through `&self` because the
    /// task is shared.
    frame_number: AtomicI64,
    trace_task_id: u64,
}

static NEXT_TRACE_TASK_ID: AtomicU64 = AtomicU64::new(1);

impl TaskBase {
    /// `Task::Task()`. The initial frame number is -1, and the trace id is new.
    pub fn new() -> Self {
        Self {
            state: TaskState::new(),
            frame_number: AtomicI64::new(-1),
            // Stand-in for `base::trace_event::GetNextGlobalTraceId()`: a
            // process-wide counter that never gives zero.
            trace_task_id: NEXT_TRACE_TASK_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// The state of the task.
    pub fn state(&self) -> &TaskState {
        &self.state
    }

    /// Sets the frame number.
    pub fn set_frame_number(&self, frame_number: i64) {
        self.frame_number.store(frame_number, Ordering::Relaxed);
    }

    /// The frame number.
    pub fn frame_number(&self) -> i64 {
        self.frame_number.load(Ordering::Relaxed)
    }

    /// The trace flow id of the task.
    pub fn trace_task_id(&self) -> u64 {
        self.trace_task_id
    }
}

impl Default for TaskBase {
    fn default() -> Self {
        Self::new()
    }
}

/// `TaskState::Value`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    New,
    Scheduled,
    Running,
    Finished,
    Canceled,
}

/// `cc::TaskState`: the life cycle of a task.
///
/// The state is set through `&self` because the task is shared. The methods
/// are called under the lock of the work queue, as in C++.
#[derive(Debug)]
pub struct TaskState {
    value: Mutex<Value>,
}

impl TaskState {
    /// `TaskState()`: new tasks start in the new state. Only `TaskBase` creates
    /// a state.
    fn new() -> Self {
        Self {
            value: Mutex::new(Value::New),
        }
    }

    fn get(&self) -> Value {
        *self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, value: Value) {
        *self.value.lock().unwrap_or_else(PoisonError::into_inner) = value;
    }

    /// `IsNew()`.
    pub fn is_new(&self) -> bool {
        self.get() == Value::New
    }

    /// `IsScheduled()`.
    pub fn is_scheduled(&self) -> bool {
        self.get() == Value::Scheduled
    }

    /// `IsRunning()`.
    pub fn is_running(&self) -> bool {
        self.get() == Value::Running
    }

    /// `IsFinished()`.
    pub fn is_finished(&self) -> bool {
        self.get() == Value::Finished
    }

    /// `IsCanceled()`.
    pub fn is_canceled(&self) -> bool {
        self.get() == Value::Canceled
    }

    /// `Reset()`: sets the state to new.
    pub fn reset(&self) {
        self.set(Value::New);
    }

    /// `DidSchedule()`.
    pub fn did_schedule(&self) {
        debug_assert!(
            self.get() == Value::New,
            "Task should be in NEW state to get scheduled."
        );
        self.set(Value::Scheduled);
    }

    /// `DidStart()`.
    pub fn did_start(&self) {
        debug_assert!(
            self.get() == Value::Scheduled,
            "Task should be only in SCHEDULED state to start, that is it should \
             not be started or finished."
        );
        self.set(Value::Running);
    }

    /// `DidFinish()`.
    pub fn did_finish(&self) {
        debug_assert!(
            self.get() == Value::Running,
            "Task should be running and not finished earlier."
        );
        self.set(Value::Finished);
    }

    /// `DidCancel()`.
    pub fn did_cancel(&self) {
        debug_assert!(
            matches!(self.get(), Value::New | Value::Scheduled),
            "Task should be either new or scheduled to get canceled."
        );
        self.set(Value::Canceled);
    }
}

/// `TaskState::ToString()`.
impl fmt::Display for TaskState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.get() {
            Value::New => "NEW",
            Value::Scheduled => "SCHEDULED",
            Value::Running => "RUNNING",
            Value::Finished => "FINISHED",
            Value::Canceled => "CANCELED",
        })
    }
}

impl Drop for TaskState {
    /// `~TaskState()`: a running task must not be destroyed, and a scheduled
    /// task must end as finished or canceled.
    fn drop(&mut self) {
        let value = self.get();
        debug_assert!(
            value != Value::Running,
            "Running task should never get destroyed."
        );
        debug_assert!(
            value == Value::Finished || value == Value::Canceled,
            "Task, if scheduled, should get concluded either in FINISHED or CANCELED state."
        );
    }
}

/// `TaskGraph::Node`: a task with its category, priority and the number of
/// dependencies that are not yet done.
#[derive(Clone)]
pub struct TaskGraphNode {
    pub task: Arc<dyn Task>,
    pub category: u16,
    pub priority: u16,
    pub dependencies: u32,
    pub has_external_dependency: bool,
}

impl TaskGraphNode {
    /// `Node(task, category, priority, dependencies)`.
    pub fn new(task: Arc<dyn Task>, category: u16, priority: u16, dependencies: u32) -> Self {
        Self::with_external_dependency(task, category, priority, dependencies, false)
    }

    /// `Node(task, category, priority, dependencies, has_external_dependency)`.
    pub fn with_external_dependency(
        task: Arc<dyn Task>,
        category: u16,
        priority: u16,
        dependencies: u32,
        has_external_dependency: bool,
    ) -> Self {
        Self {
            task,
            category,
            priority,
            dependencies,
            has_external_dependency,
        }
    }
}

/// `TaskGraph::Edge`: `dependent` depends on `task`. Both are strong references,
/// so an edge never refers to a freed task.
#[derive(Clone)]
pub struct TaskGraphEdge {
    pub task: Arc<dyn Task>,
    pub dependent: Arc<dyn Task>,
}

impl TaskGraphEdge {
    /// `Edge(task, dependent)`.
    pub fn new(task: Arc<dyn Task>, dependent: Arc<dyn Task>) -> Self {
        Self { task, dependent }
    }
}

/// `cc::TaskGraph`: the nodes and the edges of a graph.
#[derive(Default)]
pub struct TaskGraph {
    pub nodes: Vec<TaskGraphNode>,
    pub edges: Vec<TaskGraphEdge>,
}

impl TaskGraph {
    /// `Swap(TaskGraph* other)`.
    pub fn swap(&mut self, other: &mut TaskGraph) {
        std::mem::swap(&mut self.nodes, &mut other.nodes);
        std::mem::swap(&mut self.edges, &mut other.edges);
    }

    /// `Reset()`: the edges go first, as in C++.
    pub fn reset(&mut self) {
        self.edges.clear();
        self.nodes.clear();
    }
}
