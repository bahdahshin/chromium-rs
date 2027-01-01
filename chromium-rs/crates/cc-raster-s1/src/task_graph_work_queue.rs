// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/task_graph_work_queue.h` and `.cc`.
//!
//! C++ keeps raw pointers from the ready queues to the task namespaces. Here a
//! [`NamespaceToken`] takes the place of each pointer, and the namespace is
//! looked up in the map. A namespace is removed only when it has no running or
//! ready tasks, so a token in a queue always names a namespace.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::heap;
use crate::task::{Task, TaskGraph, TaskGraphNode, TaskVector};
use crate::task_graph_runner::NamespaceToken;

/// `TaskGraphWorkQueue::CategorizedTask`: a category with a running task.
pub type CategorizedTask = (u16, Arc<dyn Task>);

/// `TaskGraphWorkQueue::PrioritizedTask`: a task that is ready to run.
#[derive(Clone)]
pub struct PrioritizedTask {
    pub task: Arc<dyn Task>,
    /// The namespace of the task (`task_namespace` in C++).
    pub task_namespace: NamespaceToken,
    pub category: u16,
    pub priority: u16,
}

/// `TaskGraphWorkQueue::TaskNamespace`: the graph and the tasks of one client.
#[derive(Default)]
pub struct TaskNamespace {
    /// The current task graph.
    pub graph: TaskGraph,
    /// The ready tasks of each category, in heaps.
    pub ready_to_run_tasks: BTreeMap<u16, Vec<PrioritizedTask>>,
    /// Completed tasks that the origin thread has not collected yet.
    pub completed_tasks: TaskVector,
    /// The running tasks.
    pub running_tasks: Vec<CategorizedTask>,
}

/// `TaskGraphWorkQueue::ReadyNamespaces`: for each category, the namespaces
/// with a ready task in that category, in a heap.
pub type ReadyNamespaces = BTreeMap<u16, Vec<NamespaceToken>>;

type TaskNamespaceMap = BTreeMap<NamespaceToken, TaskNamespace>;

/// `cc::TaskGraphWorkQueue`: the queue of tasks that the task graph runners use.
/// It is not thread-safe; the runner holds the lock.
pub struct TaskGraphWorkQueue {
    namespaces: TaskNamespaceMap,
    ready_to_run_namespaces: ReadyNamespaces,
    next_namespace_id: i32,
}

/// `CompareTaskPriority`: the lower number runs first, so `a` is less when its
/// priority number is higher.
fn compare_task_priority(a: &PrioritizedTask, b: &PrioritizedTask) -> bool {
    a.priority > b.priority
}

/// The priority of the first ready task of `token` in `category`. The C++ code
/// calls `.at()` here, and the callers keep the namespace ready.
fn front_priority(namespaces: &TaskNamespaceMap, token: NamespaceToken, category: u16) -> u16 {
    namespaces
        .get(&token)
        .and_then(|ns| ns.ready_to_run_tasks.get(&category))
        .and_then(|tasks| tasks.first())
        .map(|task| task.priority)
        .unwrap_or_else(|| panic!("ready namespace has no ready task in its category"))
}

/// `CompareTaskNamespacePriority(category)`: compares the first ready task of
/// each namespace.
fn namespace_less(
    namespaces: &TaskNamespaceMap,
    category: u16,
) -> impl FnMut(&NamespaceToken, &NamespaceToken) -> bool + '_ {
    move |a, b| front_priority(namespaces, *a, category) > front_priority(namespaces, *b, category)
}

/// `RebuildNamespaceHeaps`.
fn rebuild_namespace_heaps(ready: &mut ReadyNamespaces, namespaces: &TaskNamespaceMap) {
    for (category, list) in ready.iter_mut() {
        heap::make_heap(list, namespace_less(namespaces, *category));
    }
}

/// The address of a task, which is its identity.
fn task_key(task: &Arc<dyn Task>) -> usize {
    Arc::as_ptr(task).cast::<()>() as usize
}

/// The indices of the dependent nodes of `task`, in the order of the edges.
/// This is the `DependentIterator` of C++.
fn dependent_node_indices(graph: &TaskGraph, task: &Arc<dyn Task>) -> Vec<usize> {
    let mut indices = Vec::new();
    for edge in &graph.edges {
        if !Arc::ptr_eq(&edge.task, task) {
            continue;
        }
        match graph
            .nodes
            .iter()
            .position(|node| Arc::ptr_eq(&node.task, &edge.dependent))
        {
            Some(index) => indices.push(index),
            None => panic!("CHECK failed: dependent node not found in task graph"),
        }
    }
    indices
}

/// `DecrementNodeDependencies`. Returns true if the task became ready to run.
/// The caller rebuilds the heap of namespaces when it needs to.
fn decrement_node_dependencies(
    node: &mut TaskGraphNode,
    token: NamespaceToken,
    ready_tasks: &mut BTreeMap<u16, Vec<PrioritizedTask>>,
    ready_namespaces: &mut ReadyNamespaces,
) -> bool {
    debug_assert!(node.dependencies > 0);
    node.dependencies = node.dependencies.wrapping_sub(1);
    // The task is ready if it has no dependencies left and is new.
    if node.dependencies != 0 || !node.task.state().is_new() {
        return false;
    }
    let list = ready_tasks.entry(node.category).or_default();
    let was_empty = list.is_empty();
    node.task.state().did_schedule();
    list.push(PrioritizedTask {
        task: Arc::clone(&node.task),
        task_namespace: token,
        category: node.category,
        priority: node.priority,
    });
    heap::push_heap(list, compare_task_priority);
    // The namespace is ready if it has a ready task. It is added when it
    // becomes ready.
    if was_empty {
        let namespaces = ready_namespaces.entry(node.category).or_default();
        debug_assert!(!namespaces.contains(&token));
        namespaces.push(token);
    }
    true
}

impl Default for TaskGraphWorkQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskGraphWorkQueue {
    /// `TaskGraphWorkQueue()`.
    pub fn new() -> Self {
        Self {
            namespaces: BTreeMap::new(),
            ready_to_run_namespaces: BTreeMap::new(),
            next_namespace_id: 1,
        }
    }

    /// Returns a token that is unique in this queue.
    pub fn generate_namespace_token(&mut self) -> NamespaceToken {
        let token = NamespaceToken::new(self.next_namespace_id);
        self.next_namespace_id = self.next_namespace_id.wrapping_add(1);
        debug_assert!(!self.namespaces.contains_key(&token));
        token
    }

    /// Replaces the graph of a namespace with `graph`. The tasks of the old graph
    /// that are not in the new graph are canceled, unless they are running.
    pub fn schedule_tasks(&mut self, token: NamespaceToken, graph: &mut TaskGraph) {
        let namespaces = &mut self.namespaces;
        let ready_namespaces = &mut self.ready_to_run_namespaces;
        let ns = namespaces.entry(token).or_default();

        // First adjust the number of dependencies to reflect completed tasks.
        for task in &ns.completed_tasks {
            for index in dependent_node_indices(graph, task) {
                if let Some(node) = graph.nodes.get_mut(index) {
                    debug_assert!(node.dependencies > 0);
                    node.dependencies = node.dependencies.wrapping_sub(1);
                }
            }
        }

        // Build the new ready queue and remove the nodes of the old graph.
        for list in ns.ready_to_run_tasks.values_mut() {
            list.clear();
        }
        for node in &graph.nodes {
            // Remove the old node of this task. What is left in the old graph is
            // the nodes that are no longer needed.
            if let Some(old_index) = ns
                .graph
                .nodes
                .iter()
                .position(|old| Arc::ptr_eq(&old.task, &node.task))
            {
                let last = ns.graph.nodes.len() - 1;
                ns.graph.nodes.swap(old_index, last);
                // A task scheduled again but not yet started is new again, so it
                // can be inserted into the new ready queue.
                if node.task.state().is_scheduled() {
                    node.task.state().reset();
                }
                ns.graph.nodes.pop();
            }

            // The task is not ready while its dependencies are not satisfied.
            if node.dependencies != 0 {
                continue;
            }
            if node.task.state().is_finished() {
                continue;
            }
            if ns
                .running_tasks
                .iter()
                .any(|(_, running)| Arc::ptr_eq(running, &node.task))
            {
                continue;
            }
            node.task.state().did_schedule();
            ns.ready_to_run_tasks
                .entry(node.category)
                .or_default()
                .push(PrioritizedTask {
                    task: Arc::clone(&node.task),
                    task_namespace: token,
                    category: node.category,
                    priority: node.priority,
                });
        }
        for list in ns.ready_to_run_tasks.values_mut() {
            heap::make_heap(list, compare_task_priority);
        }

        // Swap the task graph. `graph` now holds the old graph.
        ns.graph.swap(graph);

        // Cancel the tasks of the old graph that are not finished or running.
        for node in &graph.nodes {
            if node.task.state().is_finished() {
                continue;
            }
            if ns
                .running_tasks
                .iter()
                .any(|(_, running)| Arc::ptr_eq(running, &node.task))
            {
                continue;
            }
            debug_assert!(!ns
                .completed_tasks
                .iter()
                .any(|done| Arc::ptr_eq(done, &node.task)));
            node.task.state().did_cancel();
            ns.completed_tasks.push(Arc::clone(&node.task));
        }

        // Build the new ready namespace queue.
        for list in ready_namespaces.values_mut() {
            list.clear();
        }
        for (namespace_token, task_namespace) in namespaces.iter() {
            for (category, list) in &task_namespace.ready_to_run_tasks {
                if !list.is_empty() {
                    ready_namespaces
                        .entry(*category)
                        .or_default()
                        .push(*namespace_token);
                }
            }
        }
        rebuild_namespace_heaps(ready_namespaces, namespaces);
    }

    /// Takes the next task of `category` to run. The task is then running.
    pub fn get_next_task_to_run(&mut self, category: u16) -> PrioritizedTask {
        let namespaces = &self.namespaces;
        let ready_namespaces = self.ready_to_run_namespaces.entry(category).or_default();
        debug_assert!(!ready_namespaces.is_empty());

        // Take the namespace with the top priority task.
        heap::pop_heap(ready_namespaces, namespace_less(namespaces, category));
        let Some(token) = ready_namespaces.pop() else {
            panic!("ready namespace heap is empty");
        };

        // Take the top priority task of that namespace.
        let Some(task_namespace) = self.namespaces.get_mut(&token) else {
            panic!("ready namespace is not in the queue");
        };
        let ready_tasks = task_namespace
            .ready_to_run_tasks
            .entry(category)
            .or_default();
        debug_assert!(!ready_tasks.is_empty());
        heap::pop_heap(ready_tasks, compare_task_priority);
        let Some(task) = ready_tasks.pop() else {
            panic!("ready task heap is empty");
        };
        let more_ready = !ready_tasks.is_empty();

        // The namespace stays ready while it has ready tasks in this category.
        if more_ready {
            let ready_namespaces = self.ready_to_run_namespaces.entry(category).or_default();
            ready_namespaces.push(token);
            heap::push_heap(ready_namespaces, namespace_less(&self.namespaces, category));
        }

        // Add the task to the running tasks.
        task.task.state().did_start();
        if let Some(task_namespace) = self.namespaces.get_mut(&token) {
            task_namespace
                .running_tasks
                .push((task.category, Arc::clone(&task.task)));
        }
        task
    }

    /// Signals that an external dependency of `task` has completed. Returns true
    /// if the task became ready to run.
    pub fn external_dependency_completed_for_task(
        &mut self,
        token: NamespaceToken,
        task: Arc<dyn Task>,
    ) -> bool {
        let namespaces = &mut self.namespaces;
        let ready_namespaces = &mut self.ready_to_run_namespaces;
        let (became_ready, category) = match namespaces.get_mut(&token) {
            None => {
                assert!(
                    task.state().is_canceled(),
                    "CHECK failed: namespace is missing for a task that is not canceled"
                );
                return false;
            }
            Some(ns) => {
                let Some(node) = ns
                    .graph
                    .nodes
                    .iter_mut()
                    .find(|node| Arc::ptr_eq(&node.task, &task))
                else {
                    return false;
                };
                node.has_external_dependency = false;
                let category = node.category;
                let became_ready = decrement_node_dependencies(
                    node,
                    token,
                    &mut ns.ready_to_run_tasks,
                    ready_namespaces,
                );
                (became_ready, category)
            }
        };
        // The heap of namespaces is rebuilt after a task became ready.
        if became_ready {
            let list = ready_namespaces.entry(category).or_default();
            heap::make_heap(list, namespace_less(namespaces, category));
        }
        became_ready
    }

    /// Marks `completed_task` as completed. Its dependents are updated, and the
    /// task moves to the completed tasks of its namespace.
    pub fn complete_task(&mut self, completed_task: PrioritizedTask) {
        let token = completed_task.task_namespace;
        let task = completed_task.task;
        let namespaces = &mut self.namespaces;
        let ready_namespaces = &mut self.ready_to_run_namespaces;

        // Remove the task from the running tasks.
        let Some(ns) = namespaces.get_mut(&token) else {
            panic!("CHECK failed: namespace of a running task is missing");
        };
        let Some(running_index) = ns
            .running_tasks
            .iter()
            .position(|(_, running)| Arc::ptr_eq(running, &task))
        else {
            panic!("CHECK failed: completed task is not running");
        };
        let last = ns.running_tasks.len() - 1;
        ns.running_tasks.swap(running_index, last);
        ns.running_tasks.pop();

        // Decrement the dependents, and note whether a namespace may have moved.
        let mut has_heap_properties = true;
        for index in dependent_node_indices(&ns.graph, &task) {
            if let Some(node) = ns.graph.nodes.get_mut(index) {
                let became_ready = decrement_node_dependencies(
                    node,
                    token,
                    &mut ns.ready_to_run_tasks,
                    ready_namespaces,
                );
                has_heap_properties &= !became_ready;
            }
        }

        // Rearrange the namespaces so that they form a heap again.
        if !has_heap_properties {
            rebuild_namespace_heaps(ready_namespaces, namespaces);
        }

        task.state().did_finish();
        if let Some(ns) = namespaces.get_mut(&token) {
            ns.completed_tasks.push(task);
        }
    }

    /// Moves the completed tasks of `token` into `completed_tasks`, which must be
    /// empty. A namespace that has finished all its tasks is removed.
    pub fn collect_completed_tasks(
        &mut self,
        token: NamespaceToken,
        completed_tasks: &mut TaskVector,
    ) {
        let Some(ns) = self.namespaces.get_mut(&token) else {
            return;
        };
        debug_assert!(completed_tasks.is_empty());
        std::mem::swap(completed_tasks, &mut ns.completed_tasks);
        if !Self::has_finished_running_tasks_in_namespace(ns) {
            return;
        }
        debug_assert!(ns.completed_tasks.is_empty());
        debug_assert!(!Self::has_ready_to_run_tasks_in_namespace(ns));
        debug_assert!(ns.running_tasks.is_empty());
        self.namespaces.remove(&token);
    }

    /// Returns the namespace of `token`, if it is in the queue.
    pub fn get_namespace_for_token(&self, token: NamespaceToken) -> Option<&TaskNamespace> {
        self.namespaces.get(&token)
    }

    /// True if the namespace has a ready task in some category.
    pub fn has_ready_to_run_tasks_in_namespace(ns: &TaskNamespace) -> bool {
        ns.ready_to_run_tasks.values().any(|list| !list.is_empty())
    }

    /// True if a node of the namespace waits for an external dependency.
    pub fn has_tasks_blocked_on_external_dependency_in_namespace(ns: &TaskNamespace) -> bool {
        ns.graph
            .nodes
            .iter()
            .any(|node| node.has_external_dependency)
    }

    /// True if no task of the namespace is running, ready or blocked on an
    /// external dependency.
    pub fn has_finished_running_tasks_in_namespace(ns: &TaskNamespace) -> bool {
        ns.running_tasks.is_empty()
            && !Self::has_ready_to_run_tasks_in_namespace(ns)
            && !Self::has_tasks_blocked_on_external_dependency_in_namespace(ns)
    }

    /// Like [`Self::has_finished_running_tasks_in_namespace`], for the namespace of
    /// `token`. A namespace that is not in the queue has finished.
    pub fn has_finished_running_tasks_for_token(&self, token: NamespaceToken) -> bool {
        self.namespaces
            .get(&token)
            .is_none_or(Self::has_finished_running_tasks_in_namespace)
    }

    /// True if a namespace has a ready task in some category.
    pub fn has_ready_to_run_tasks(&self) -> bool {
        self.ready_to_run_namespaces
            .values()
            .any(|list| !list.is_empty())
    }

    /// True if a namespace has a ready task in `category`.
    pub fn has_ready_to_run_tasks_for_category(&self, category: u16) -> bool {
        self.ready_to_run_namespaces
            .get(&category)
            .is_some_and(|list| !list.is_empty())
    }

    /// True if the queue has a namespace.
    pub fn has_any_namespaces(&self) -> bool {
        !self.namespaces.is_empty()
    }

    /// True if every namespace has finished running its tasks.
    pub fn has_finished_running_tasks_in_all_namespaces(&self) -> bool {
        self.namespaces
            .values()
            .all(Self::has_finished_running_tasks_in_namespace)
    }

    /// The namespaces with ready tasks, by category.
    pub fn ready_to_run_namespaces(&self) -> &ReadyNamespaces {
        &self.ready_to_run_namespaces
    }

    /// The number of running tasks.
    pub fn num_running_tasks(&self) -> usize {
        self.namespaces
            .values()
            .map(|ns| ns.running_tasks.len())
            .sum()
    }

    /// The number of running tasks in `category`.
    pub fn num_running_tasks_for_category(&self, category: u16) -> usize {
        self.namespaces
            .values()
            .flat_map(|ns| ns.running_tasks.iter())
            .filter(|(running_category, _)| *running_category == category)
            .count()
    }

    /// The number of ready tasks in `category`.
    pub fn num_ready_tasks_for_category(&self, category: u16) -> usize {
        let Some(list) = self.ready_to_run_namespaces.get(&category) else {
            return 0;
        };
        list.iter()
            .filter_map(|token| self.namespaces.get(token))
            .map(|ns| ns.ready_to_run_tasks.get(&category).map_or(0, Vec::len))
            .sum()
    }

    /// True if the dependency counts of `graph` do not match its edges and
    /// external dependencies. Each node must have one count for each edge into
    /// it, and one more for an external dependency.
    pub fn dependency_mismatch(graph: &TaskGraph) -> bool {
        let mut dependencies: HashMap<usize, usize> = HashMap::new();
        for edge in &graph.edges {
            *dependencies.entry(task_key(&edge.dependent)).or_insert(0) += 1;
        }
        for node in &graph.nodes {
            let mut count = dependencies
                .get(&task_key(&node.task))
                .copied()
                .unwrap_or(0);
            if node.has_external_dependency {
                count += 1;
            }
            if count != node.dependencies as usize {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `cc/raster/task_graph_work_queue_unittest.cc`.

    use super::*;
    use crate::task::{TaskBase, TaskGraphEdge};

    /// `FakeTaskImpl`: a task that does nothing.
    struct FakeTaskImpl {
        base: TaskBase,
    }

    impl Task for FakeTaskImpl {
        fn task_base(&self) -> &TaskBase {
            &self.base
        }

        fn run_on_worker_thread(&self) {}
    }

    fn fake_task() -> Arc<dyn Task> {
        Arc::new(FakeTaskImpl {
            base: TaskBase::new(),
        })
    }

    fn node(
        task: &Arc<dyn Task>,
        category: u16,
        priority: u16,
        dependencies: u32,
    ) -> TaskGraphNode {
        TaskGraphNode::new(Arc::clone(task), category, priority, dependencies)
    }

    /// Runs the next task of `category`, and checks that it is `expected`.
    fn run_next(work_queue: &mut TaskGraphWorkQueue, category: u16, expected: &Arc<dyn Task>) {
        let prioritized = work_queue.get_next_task_to_run(category);
        assert!(Arc::ptr_eq(&prioritized.task, expected));
        work_queue.complete_task(prioritized);
    }

    #[test]
    fn test_changing_dependency() {
        let mut work_queue = TaskGraphWorkQueue::new();
        let token = work_queue.generate_namespace_token();

        // Create a graph with one task.
        let mut graph1 = TaskGraph::default();
        let task = fake_task();
        graph1.nodes.push(node(&task, 0, 0, 0));

        // Schedule the graph.
        work_queue.schedule_tasks(token, &mut graph1);

        // Run the task.
        let prioritized_task = work_queue.get_next_task_to_run(0);
        work_queue.complete_task(prioritized_task);

        // Create a graph where task1 has a dependency.
        let mut graph2 = TaskGraph::default();
        let dependency_task = fake_task();
        graph2.nodes.push(node(&task, 0, 0, 1));
        graph2.nodes.push(node(&dependency_task, 0, 0, 0));
        graph2.edges.push(TaskGraphEdge::new(
            Arc::clone(&dependency_task),
            Arc::clone(&task),
        ));

        // Schedule the second graph.
        work_queue.schedule_tasks(token, &mut graph2);

        // Run the dependency task.
        run_next(&mut work_queue, 0, &dependency_task);

        // No task is ready to run, as the dependent task already completed.
        assert!(!work_queue.has_ready_to_run_tasks());
    }

    #[test]
    fn test_task_with_different_category() {
        let mut work_queue = TaskGraphWorkQueue::new();
        let token = work_queue.generate_namespace_token();

        // Create a graph where `task` has dependencies.
        let mut graph = TaskGraph::default();
        let task = fake_task();
        let dependency_task1 = fake_task();
        let dependency_task2 = fake_task();
        let dependency_task3 = fake_task();

        graph.nodes.push(node(&task, 0, 0, 3));
        graph.nodes.push(node(&dependency_task1, 0, 0, 0));
        graph.nodes.push(node(&dependency_task2, 1, 0, 0));
        graph.nodes.push(node(&dependency_task3, 2, 0, 0));

        graph.edges.push(TaskGraphEdge::new(
            Arc::clone(&dependency_task1),
            Arc::clone(&task),
        ));
        graph.edges.push(TaskGraphEdge::new(
            Arc::clone(&dependency_task2),
            Arc::clone(&task),
        ));
        graph.edges.push(TaskGraphEdge::new(
            Arc::clone(&dependency_task3),
            Arc::clone(&task),
        ));

        // Schedule the graph.
        work_queue.schedule_tasks(token, &mut graph);

        // Run `dependency_task1` from category 0.
        run_next(&mut work_queue, 0, &dependency_task1);
        assert!(work_queue.has_ready_to_run_tasks());
        assert!(!work_queue.has_ready_to_run_tasks_for_category(0));
        assert!(work_queue.has_ready_to_run_tasks_for_category(1));
        assert!(work_queue.has_ready_to_run_tasks_for_category(2));

        // Run `dependency_task2` from category 1.
        run_next(&mut work_queue, 1, &dependency_task2);
        assert!(work_queue.has_ready_to_run_tasks());
        assert!(!work_queue.has_ready_to_run_tasks_for_category(0));
        assert!(!work_queue.has_ready_to_run_tasks_for_category(1));
        assert!(work_queue.has_ready_to_run_tasks_for_category(2));

        // Run `dependency_task3` from category 2.
        run_next(&mut work_queue, 2, &dependency_task3);
        assert!(work_queue.has_ready_to_run_tasks());
        // Once all dependencies from different categories completed, `task` turns
        // ready to run.
        assert!(work_queue.has_ready_to_run_tasks_for_category(0));
        assert!(!work_queue.has_ready_to_run_tasks_for_category(1));
        assert!(!work_queue.has_ready_to_run_tasks_for_category(2));

        run_next(&mut work_queue, 0, &task);
        assert!(!work_queue.has_ready_to_run_tasks());
    }

    #[test]
    fn test_task_with_different_priority() {
        let mut work_queue = TaskGraphWorkQueue::new();
        let token = work_queue.generate_namespace_token();
        {
            // Create a graph where `task` has a dependency.
            let mut graph = TaskGraph::default();
            let task = fake_task();
            let dependency_task1 = fake_task();
            let dependency_task2 = fake_task();
            let dependency_task3 = fake_task();

            // `task` has the lowest priority and 3 dependencies, so it runs last.
            graph.nodes.push(node(&task, 0, 2, 3));
            graph.nodes.push(node(&dependency_task1, 0, 3, 0));
            graph.nodes.push(node(&dependency_task2, 0, 2, 0));
            graph.nodes.push(node(&dependency_task3, 0, 1, 0));

            graph.edges.push(TaskGraphEdge::new(
                Arc::clone(&dependency_task1),
                Arc::clone(&task),
            ));
            graph.edges.push(TaskGraphEdge::new(
                Arc::clone(&dependency_task2),
                Arc::clone(&task),
            ));
            graph.edges.push(TaskGraphEdge::new(
                Arc::clone(&dependency_task3),
                Arc::clone(&task),
            ));

            // Schedule the graph.
            work_queue.schedule_tasks(token, &mut graph);

            run_next(&mut work_queue, 0, &dependency_task3);
            assert!(work_queue.has_ready_to_run_tasks());

            run_next(&mut work_queue, 0, &dependency_task2);
            assert!(work_queue.has_ready_to_run_tasks());

            run_next(&mut work_queue, 0, &dependency_task1);
            assert!(work_queue.has_ready_to_run_tasks());

            // `task` runs last.
            run_next(&mut work_queue, 0, &task);
            assert!(!work_queue.has_ready_to_run_tasks());
        }

        {
            // Create a graph where `task` has dependencies.
            let mut graph = TaskGraph::default();
            let task = fake_task();
            let dependency_task1 = fake_task();
            let dependency_task2 = fake_task();
            let dependency_task3 = fake_task();

            // `task` has the highest priority and 3 dependencies, so it also runs last.
            graph.nodes.push(node(&task, 0, 0, 3));
            graph.nodes.push(node(&dependency_task1, 0, 3, 0));
            graph.nodes.push(node(&dependency_task2, 0, 2, 0));
            graph.nodes.push(node(&dependency_task3, 0, 1, 0));

            graph.edges.push(TaskGraphEdge::new(
                Arc::clone(&dependency_task1),
                Arc::clone(&task),
            ));
            graph.edges.push(TaskGraphEdge::new(
                Arc::clone(&dependency_task2),
                Arc::clone(&task),
            ));
            graph.edges.push(TaskGraphEdge::new(
                Arc::clone(&dependency_task3),
                Arc::clone(&task),
            ));

            // Schedule the graph.
            work_queue.schedule_tasks(token, &mut graph);

            run_next(&mut work_queue, 0, &dependency_task3);
            assert!(work_queue.has_ready_to_run_tasks());

            run_next(&mut work_queue, 0, &dependency_task2);
            assert!(work_queue.has_ready_to_run_tasks());

            run_next(&mut work_queue, 0, &dependency_task1);
            assert!(work_queue.has_ready_to_run_tasks());

            // `task` runs last.
            run_next(&mut work_queue, 0, &task);
            assert!(!work_queue.has_ready_to_run_tasks());
        }
    }

    #[test]
    fn external_dependency() {
        let mut work_queue = TaskGraphWorkQueue::new();
        let token = work_queue.generate_namespace_token();

        // Create a graph where `task` has an external dependency.
        let mut graph = TaskGraph::default();
        let task = fake_task();

        let category: u16 = 5;
        let priority: u16 = 7;

        graph.nodes.push(TaskGraphNode::with_external_dependency(
            Arc::clone(&task),
            category,
            priority,
            1,
            true,
        ));
        work_queue.schedule_tasks(token, &mut graph);
        assert!(!TaskGraphWorkQueue::dependency_mismatch(&graph));
        assert!(!work_queue.has_ready_to_run_tasks());
        assert!(!work_queue.has_finished_running_tasks_in_all_namespaces());
        let task_namespace = work_queue
            .get_namespace_for_token(token)
            .expect("namespace");
        assert!(
            TaskGraphWorkQueue::has_tasks_blocked_on_external_dependency_in_namespace(
                task_namespace
            )
        );

        // Complete the external dependency; `task` should be ready to run.
        work_queue.external_dependency_completed_for_task(token, Arc::clone(&task));
        assert!(!TaskGraphWorkQueue::dependency_mismatch(&graph));
        assert!(work_queue.has_ready_to_run_tasks());
        let task_namespace = work_queue
            .get_namespace_for_token(token)
            .expect("namespace");
        assert!(
            !TaskGraphWorkQueue::has_tasks_blocked_on_external_dependency_in_namespace(
                task_namespace
            )
        );
        let prioritized_dependency_task = work_queue.get_next_task_to_run(category);
        assert!(Arc::ptr_eq(&prioritized_dependency_task.task, &task));

        work_queue.complete_task(prioritized_dependency_task);
    }
}
