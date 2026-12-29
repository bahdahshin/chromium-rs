// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Field tables of the privacy filter: which fields of the trace proto may be
//! written. Generated from `services/tracing/perfetto/privacy_filtered_fields-inl.h`
//! by a script that only reads the tables.

/// `tracing::MessageInfo`: the fields of one message that may be written.
///
/// `accepted_field_ids` replaces the C++ list that ends with -1. `sub_messages`
/// has one entry per accepted field, and `None` for fields that are plain values.
/// It is `None` if the message has no sub messages at all.
#[derive(Debug)]
pub struct MessageInfo {
    pub accepted_field_ids: &'static [i32],
    pub sub_messages: Option<&'static [Option<&'static MessageInfo>]>,
}

static CLOCK_INDICES: &[i32] = &[1, 2, 3, 4];
pub static CLOCK: MessageInfo = MessageInfo {
    accepted_field_ids: CLOCK_INDICES,
    sub_messages: None,
};
static CLOCK_SNAPSHOT_INDICES: &[i32] = &[1, 2];
static CLOCK_SNAPSHOT_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[Some(&CLOCK), None];
pub static CLOCK_SNAPSHOT: MessageInfo = MessageInfo {
    accepted_field_ids: CLOCK_SNAPSHOT_INDICES,
    sub_messages: Some(CLOCK_SNAPSHOT_COMPLEX_MESSAGES),
};
static TASK_EXECUTION_INDICES: &[i32] = &[1];
pub static TASK_EXECUTION: MessageInfo = MessageInfo {
    accepted_field_ids: TASK_EXECUTION_INDICES,
    sub_messages: None,
};
static LEGACY_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 6, 8, 9, 10, 11, 12, 13, 14, 18, 19];
pub static LEGACY_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: LEGACY_EVENT_INDICES,
    sub_messages: None,
};
static MAJOR_STATE_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static MAJOR_STATE: MessageInfo = MessageInfo {
    accepted_field_ids: MAJOR_STATE_INDICES,
    sub_messages: None,
};
static MINOR_STATE_INDICES: &[i32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
];
pub static MINOR_STATE: MessageInfo = MessageInfo {
    accepted_field_ids: MINOR_STATE_INDICES,
    sub_messages: None,
};
static CHROME_COMPOSITOR_STATE_MACHINE_INDICES: &[i32] = &[1, 2];
static CHROME_COMPOSITOR_STATE_MACHINE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[Some(&MAJOR_STATE), Some(&MINOR_STATE)];
pub static CHROME_COMPOSITOR_STATE_MACHINE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_COMPOSITOR_STATE_MACHINE_INDICES,
    sub_messages: Some(CHROME_COMPOSITOR_STATE_MACHINE_COMPLEX_MESSAGES),
};
static SOURCE_LOCATION_INDICES: &[i32] = &[1, 2, 3, 4];
pub static SOURCE_LOCATION: MessageInfo = MessageInfo {
    accepted_field_ids: SOURCE_LOCATION_INDICES,
    sub_messages: None,
};
static BEGIN_FRAME_ARGS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
static BEGIN_FRAME_ARGS_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&SOURCE_LOCATION),
];
pub static BEGIN_FRAME_ARGS: MessageInfo = MessageInfo {
    accepted_field_ids: BEGIN_FRAME_ARGS_INDICES,
    sub_messages: Some(BEGIN_FRAME_ARGS_COMPLEX_MESSAGES),
};
static TIMESTAMPS_IN_US_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static TIMESTAMPS_IN_US: MessageInfo = MessageInfo {
    accepted_field_ids: TIMESTAMPS_IN_US_INDICES,
    sub_messages: None,
};
static BEGIN_IMPL_FRAME_ARGS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
static BEGIN_IMPL_FRAME_ARGS_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    None,
    Some(&BEGIN_FRAME_ARGS),
    Some(&BEGIN_FRAME_ARGS),
    Some(&TIMESTAMPS_IN_US),
];
pub static BEGIN_IMPL_FRAME_ARGS: MessageInfo = MessageInfo {
    accepted_field_ids: BEGIN_IMPL_FRAME_ARGS_INDICES,
    sub_messages: Some(BEGIN_IMPL_FRAME_ARGS_COMPLEX_MESSAGES),
};
static BEGIN_FRAME_OBSERVER_STATE_INDICES: &[i32] = &[1, 2];
static BEGIN_FRAME_OBSERVER_STATE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, Some(&BEGIN_FRAME_ARGS)];
pub static BEGIN_FRAME_OBSERVER_STATE: MessageInfo = MessageInfo {
    accepted_field_ids: BEGIN_FRAME_OBSERVER_STATE_INDICES,
    sub_messages: Some(BEGIN_FRAME_OBSERVER_STATE_COMPLEX_MESSAGES),
};
static BEGIN_FRAME_SOURCE_STATE_INDICES: &[i32] = &[1, 2, 3, 4];
static BEGIN_FRAME_SOURCE_STATE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, None, None, Some(&BEGIN_FRAME_ARGS)];
pub static BEGIN_FRAME_SOURCE_STATE: MessageInfo = MessageInfo {
    accepted_field_ids: BEGIN_FRAME_SOURCE_STATE_INDICES,
    sub_messages: Some(BEGIN_FRAME_SOURCE_STATE_COMPLEX_MESSAGES),
};
static COMPOSITOR_TIMING_HISTORY_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static COMPOSITOR_TIMING_HISTORY: MessageInfo = MessageInfo {
    accepted_field_ids: COMPOSITOR_TIMING_HISTORY_INDICES,
    sub_messages: None,
};
static CHROME_COMPOSITOR_SCHEDULER_STATE_INDICES: &[i32] =
    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17];
static CHROME_COMPOSITOR_SCHEDULER_STATE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    Some(&CHROME_COMPOSITOR_STATE_MACHINE),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&BEGIN_IMPL_FRAME_ARGS),
    Some(&BEGIN_FRAME_OBSERVER_STATE),
    Some(&BEGIN_FRAME_SOURCE_STATE),
    Some(&COMPOSITOR_TIMING_HISTORY),
];
pub static CHROME_COMPOSITOR_SCHEDULER_STATE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_COMPOSITOR_SCHEDULER_STATE_INDICES,
    sub_messages: Some(CHROME_COMPOSITOR_SCHEDULER_STATE_COMPLEX_MESSAGES),
};
static CHROME_USER_EVENT_INDICES: &[i32] = &[2];
pub static CHROME_USER_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_USER_EVENT_INDICES,
    sub_messages: None,
};
static CHROME_KEYED_SERVICE_INDICES: &[i32] = &[1];
pub static CHROME_KEYED_SERVICE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_KEYED_SERVICE_INDICES,
    sub_messages: None,
};
static CHROME_LEGACY_IPC_INDICES: &[i32] = &[1, 2];
pub static CHROME_LEGACY_IPC: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_LEGACY_IPC_INDICES,
    sub_messages: None,
};
static CHROME_HISTOGRAM_SAMPLE_INDICES: &[i32] = &[1, 3];
pub static CHROME_HISTOGRAM_SAMPLE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_HISTOGRAM_SAMPLE_INDICES,
    sub_messages: None,
};
static CHROME_FRAME_REPORTER_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 17, 18];
pub static CHROME_FRAME_REPORTER: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_FRAME_REPORTER_INDICES,
    sub_messages: None,
};
static CHROME_MESSAGE_PUMP_INDICES: &[i32] = &[1, 2];
pub static CHROME_MESSAGE_PUMP: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_MESSAGE_PUMP_INDICES,
    sub_messages: None,
};
static CHROME_MOJO_EVENT_INFO_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static CHROME_MOJO_EVENT_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_MOJO_EVENT_INFO_INDICES,
    sub_messages: None,
};
static CHROME_APPLICATION_STATE_INFO_INDICES: &[i32] = &[1];
pub static CHROME_APPLICATION_STATE_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_APPLICATION_STATE_INFO_INDICES,
    sub_messages: None,
};
static CHROME_RENDERER_SCHEDULER_STATE_INDICES: &[i32] = &[1, 2, 3];
pub static CHROME_RENDERER_SCHEDULER_STATE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_RENDERER_SCHEDULER_STATE_INDICES,
    sub_messages: None,
};
static CHROME_WINDOW_HANDLE_EVENT_INFO_INDICES: &[i32] = &[1, 2, 3];
pub static CHROME_WINDOW_HANDLE_EVENT_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_WINDOW_HANDLE_EVENT_INFO_INDICES,
    sub_messages: None,
};
static CHROME_CONTENT_SETTINGS_EVENT_INFO_INDICES: &[i32] = &[1];
pub static CHROME_CONTENT_SETTINGS_EVENT_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_CONTENT_SETTINGS_EVENT_INFO_INDICES,
    sub_messages: None,
};
static CHROME_MEMORY_PRESSURE_NOTIFICATION_INDICES: &[i32] = &[1, 2];
pub static CHROME_MEMORY_PRESSURE_NOTIFICATION: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_MEMORY_PRESSURE_NOTIFICATION_INDICES,
    sub_messages: None,
};
static CHROME_TASK_ANNOTATOR_INDICES: &[i32] = &[1, 2, 3];
pub static CHROME_TASK_ANNOTATOR: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_TASK_ANNOTATOR_INDICES,
    sub_messages: None,
};
static CHROME_BROWSER_CONTEXT_INDICES: &[i32] = &[1, 2];
pub static CHROME_BROWSER_CONTEXT: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_BROWSER_CONTEXT_INDICES,
    sub_messages: None,
};
static CHROME_PROFILE_DESTROYER_INDICES: &[i32] = &[1, 2, 4, 5, 6];
pub static CHROME_PROFILE_DESTROYER: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_PROFILE_DESTROYER_INDICES,
    sub_messages: None,
};
static CHROME_TASK_POSTED_TO_DISABLED_QUEUE_INDICES: &[i32] = &[2, 3, 4];
pub static CHROME_TASK_POSTED_TO_DISABLED_QUEUE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_TASK_POSTED_TO_DISABLED_QUEUE_INDICES,
    sub_messages: None,
};
static CHROME_TASK_GRAPH_RUNNER_INDICES: &[i32] = &[1];
pub static CHROME_TASK_GRAPH_RUNNER: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_TASK_GRAPH_RUNNER_INDICES,
    sub_messages: None,
};
static CHROME_MESSAGE_PUMP_FOR_U_I_INDICES: &[i32] = &[1, 2];
pub static CHROME_MESSAGE_PUMP_FOR_U_I: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_MESSAGE_PUMP_FOR_U_I_INDICES,
    sub_messages: None,
};
static RENDER_FRAME_IMPL_DELETION_INDICES: &[i32] = &[1, 2, 3, 4];
pub static RENDER_FRAME_IMPL_DELETION: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_FRAME_IMPL_DELETION_INDICES,
    sub_messages: None,
};
static SHOULD_SWAP_BROWSING_INSTANCES_RESULT_INDICES: &[i32] = &[1, 2];
pub static SHOULD_SWAP_BROWSING_INSTANCES_RESULT: MessageInfo = MessageInfo {
    accepted_field_ids: SHOULD_SWAP_BROWSING_INSTANCES_RESULT_INDICES,
    sub_messages: None,
};
static FRAME_TREE_NODE_INFO_INDICES: &[i32] = &[1, 2, 3, 6];
pub static FRAME_TREE_NODE_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_TREE_NODE_INFO_INDICES,
    sub_messages: None,
};
static CHROME_HASHED_PERFORMANCE_MARK_INDICES: &[i32] = &[1, 3, 5, 6];
pub static CHROME_HASHED_PERFORMANCE_MARK: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_HASHED_PERFORMANCE_MARK_INDICES,
    sub_messages: None,
};
static RENDER_PROCESS_HOST_INDICES: &[i32] = &[1, 3, 4];
static RENDER_PROCESS_HOST_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, None, Some(&CHROME_BROWSER_CONTEXT)];
pub static RENDER_PROCESS_HOST: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_PROCESS_HOST_INDICES,
    sub_messages: Some(RENDER_PROCESS_HOST_COMPLEX_MESSAGES),
};
static RENDER_PROCESS_HOST_CLEANUP_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static RENDER_PROCESS_HOST_CLEANUP: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_PROCESS_HOST_CLEANUP_INDICES,
    sub_messages: None,
};
static RENDER_PROCESS_HOST_LISTENER_INDICES: &[i32] = &[1];
pub static RENDER_PROCESS_HOST_LISTENER: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_PROCESS_HOST_LISTENER_INDICES,
    sub_messages: None,
};
static CHILD_PROCESS_LAUNCHER_PRIORITY_INDICES: &[i32] = &[1, 2, 3];
pub static CHILD_PROCESS_LAUNCHER_PRIORITY: MessageInfo = MessageInfo {
    accepted_field_ids: CHILD_PROCESS_LAUNCHER_PRIORITY_INDICES,
    sub_messages: None,
};
static RESOURCE_BUNDLE_INDICES: &[i32] = &[1];
pub static RESOURCE_BUNDLE: MessageInfo = MessageInfo {
    accepted_field_ids: RESOURCE_BUNDLE_INDICES,
    sub_messages: None,
};
static CHROME_WEB_APP_BAD_NAVIGATE_INDICES: &[i32] = &[1, 2, 4, 5, 6];
pub static CHROME_WEB_APP_BAD_NAVIGATE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_WEB_APP_BAD_NAVIGATE_INDICES,
    sub_messages: None,
};
static CHROME_EXTENSION_ID_INDICES: &[i32] = &[2];
pub static CHROME_EXTENSION_ID: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_EXTENSION_ID_INDICES,
    sub_messages: None,
};
static SITE_INSTANCE_GROUP_INDICES: &[i32] = &[1, 2, 3];
static SITE_INSTANCE_GROUP_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, None, Some(&RENDER_PROCESS_HOST)];
pub static SITE_INSTANCE_GROUP: MessageInfo = MessageInfo {
    accepted_field_ids: SITE_INSTANCE_GROUP_INDICES,
    sub_messages: Some(SITE_INSTANCE_GROUP_COMPLEX_MESSAGES),
};
static SITE_INSTANCE_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
static SITE_INSTANCE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&SITE_INSTANCE_GROUP),
];
pub static SITE_INSTANCE: MessageInfo = MessageInfo {
    accepted_field_ids: SITE_INSTANCE_INDICES,
    sub_messages: Some(SITE_INSTANCE_COMPLEX_MESSAGES),
};
static RENDER_VIEW_HOST_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static RENDER_VIEW_HOST: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_VIEW_HOST_INDICES,
    sub_messages: None,
};
static RENDER_FRAME_PROXY_HOST_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
pub static RENDER_FRAME_PROXY_HOST: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_FRAME_PROXY_HOST_INDICES,
    sub_messages: None,
};
static ANDROID_VIEW_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
pub static ANDROID_VIEW: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_VIEW_INDICES,
    sub_messages: None,
};
static ANDROID_ACTIVITY_INDICES: &[i32] = &[1, 2];
static ANDROID_ACTIVITY_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[None, Some(&ANDROID_VIEW)];
pub static ANDROID_ACTIVITY: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_ACTIVITY_INDICES,
    sub_messages: Some(ANDROID_ACTIVITY_COMPLEX_MESSAGES),
};
static ANDROID_VIEW_DUMP_INDICES: &[i32] = &[1];
static ANDROID_VIEW_DUMP_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[Some(&ANDROID_ACTIVITY)];
pub static ANDROID_VIEW_DUMP: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_VIEW_DUMP_INDICES,
    sub_messages: Some(ANDROID_VIEW_DUMP_COMPLEX_MESSAGES),
};
static PARKABLE_STRING_COMPRESS_IN_BACKGROUND_INDICES: &[i32] = &[1];
pub static PARKABLE_STRING_COMPRESS_IN_BACKGROUND: MessageInfo = MessageInfo {
    accepted_field_ids: PARKABLE_STRING_COMPRESS_IN_BACKGROUND_INDICES,
    sub_messages: None,
};
static PARKABLE_STRING_UNPARK_INDICES: &[i32] = &[1, 2];
pub static PARKABLE_STRING_UNPARK: MessageInfo = MessageInfo {
    accepted_field_ids: PARKABLE_STRING_UNPARK_INDICES,
    sub_messages: None,
};
static CHROME_SAMPLING_PROFILER_SAMPLE_COLLECTED_INDICES: &[i32] = &[1, 2, 3];
pub static CHROME_SAMPLING_PROFILER_SAMPLE_COLLECTED: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_SAMPLING_PROFILER_SAMPLE_COLLECTED_INDICES,
    sub_messages: None,
};
static RENDER_FRAME_HOST_INDICES: &[i32] = &[3, 6, 12];
pub static RENDER_FRAME_HOST: MessageInfo = MessageInfo {
    accepted_field_ids: RENDER_FRAME_HOST_INDICES,
    sub_messages: None,
};
static RENDERER_MAIN_THREAD_TASK_EXECUTION_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static RENDERER_MAIN_THREAD_TASK_EXECUTION: MessageInfo = MessageInfo {
    accepted_field_ids: RENDERER_MAIN_THREAD_TASK_EXECUTION_INDICES,
    sub_messages: None,
};
static MISSED_VSYNCS_FOR_JANK_REASON_INDICES: &[i32] = &[1, 2];
pub static MISSED_VSYNCS_FOR_JANK_REASON: MessageInfo = MessageInfo {
    accepted_field_ids: MISSED_VSYNCS_FOR_JANK_REASON_INDICES,
    sub_messages: None,
};
static REAL_INDICES: &[i32] = &[1, 2, 3, 4];
pub static REAL: MessageInfo = MessageInfo {
    accepted_field_ids: REAL_INDICES,
    sub_messages: None,
};
static SYNTHETIC_INDICES: &[i32] = &[1, 2];
pub static SYNTHETIC: MessageInfo = MessageInfo {
    accepted_field_ids: SYNTHETIC_INDICES,
    sub_messages: None,
};
static SCROLL_UPDATES_INDICES: &[i32] = &[1, 2, 3, 4];
static SCROLL_UPDATES_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[Some(&REAL), Some(&SYNTHETIC), None, None];
pub static SCROLL_UPDATES: MessageInfo = MessageInfo {
    accepted_field_ids: SCROLL_UPDATES_INDICES,
    sub_messages: Some(SCROLL_UPDATES_COMPLEX_MESSAGES),
};
static FRAME_STAGE_CALCULATION_INDICES: &[i32] = &[1, 2];
pub static FRAME_STAGE_CALCULATION: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_STAGE_CALCULATION_INDICES,
    sub_messages: None,
};
static SCROLL_JANK_V4_RESULT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
static SCROLL_JANK_V4_RESULT_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    Some(&MISSED_VSYNCS_FOR_JANK_REASON),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&SCROLL_UPDATES),
    None,
    None,
    None,
    Some(&FRAME_STAGE_CALCULATION),
    None,
];
pub static SCROLL_JANK_V4_RESULT: MessageInfo = MessageInfo {
    accepted_field_ids: SCROLL_JANK_V4_RESULT_INDICES,
    sub_messages: Some(SCROLL_JANK_V4_RESULT_COMPLEX_MESSAGES),
};
static EVENT_LATENCY_INDICES: &[i32] = &[1, 2, 4, 5, 6, 7, 8, 9, 10, 11];
static EVENT_LATENCY_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&SCROLL_JANK_V4_RESULT),
    None,
];
pub static EVENT_LATENCY: MessageInfo = MessageInfo {
    accepted_field_ids: EVENT_LATENCY_INDICES,
    sub_messages: Some(EVENT_LATENCY_COMPLEX_MESSAGES),
};
static PROCESS_SINGLETON_INDICES: &[i32] = &[1, 2];
pub static PROCESS_SINGLETON: MessageInfo = MessageInfo {
    accepted_field_ids: PROCESS_SINGLETON_INDICES,
    sub_messages: None,
};
static ANDROID_I_P_C_INDICES: &[i32] = &[1, 2];
pub static ANDROID_I_P_C: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_I_P_C_INDICES,
    sub_messages: None,
};
static CHROME_SQL_DIAGNOSTICS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
pub static CHROME_SQL_DIAGNOSTICS: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_SQL_DIAGNOSTICS_INDICES,
    sub_messages: None,
};
static SEQUENCE_MANAGER_TASK_INDICES: &[i32] = &[1, 2];
pub static SEQUENCE_MANAGER_TASK: MessageInfo = MessageInfo {
    accepted_field_ids: SEQUENCE_MANAGER_TASK_INDICES,
    sub_messages: None,
};
static ANDROID_TOOLBAR_INDICES: &[i32] = &[1, 2, 3];
pub static ANDROID_TOOLBAR: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_TOOLBAR_INDICES,
    sub_messages: None,
};
static ACTIVE_PROCESSES_INDICES: &[i32] = &[1];
pub static ACTIVE_PROCESSES: MessageInfo = MessageInfo {
    accepted_field_ids: ACTIVE_PROCESSES_INDICES,
    sub_messages: None,
};
static TAB_SWITCH_MEASUREMENT_INDICES: &[i32] = &[1, 2, 3];
pub static TAB_SWITCH_MEASUREMENT: MessageInfo = MessageInfo {
    accepted_field_ids: TAB_SWITCH_MEASUREMENT_INDICES,
    sub_messages: None,
};
static SCROLL_DELTAS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17];
pub static SCROLL_DELTAS: MessageInfo = MessageInfo {
    accepted_field_ids: SCROLL_DELTAS_INDICES,
    sub_messages: None,
};
static WIN_RENDER_AUDIO_FROM_SOURCE_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
pub static WIN_RENDER_AUDIO_FROM_SOURCE: MessageInfo = MessageInfo {
    accepted_field_ids: WIN_RENDER_AUDIO_FROM_SOURCE_INDICES,
    sub_messages: None,
};
static MAC_A_U_H_A_L_STREAM_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
pub static MAC_A_U_H_A_L_STREAM: MessageInfo = MessageInfo {
    accepted_field_ids: MAC_A_U_H_A_L_STREAM_INDICES,
    sub_messages: None,
};
static LINUX_ALSA_OUTPUT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static LINUX_ALSA_OUTPUT: MessageInfo = MessageInfo {
    accepted_field_ids: LINUX_ALSA_OUTPUT_INDICES,
    sub_messages: None,
};
static LINUX_PULSE_OUTPUT_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static LINUX_PULSE_OUTPUT: MessageInfo = MessageInfo {
    accepted_field_ids: LINUX_PULSE_OUTPUT_INDICES,
    sub_messages: None,
};
static FRAME_SINK_ID_INDICES: &[i32] = &[1, 2];
pub static FRAME_SINK_ID: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_SINK_ID_INDICES,
    sub_messages: None,
};
static CHROME_UNGUESSABLE_TOKEN_INDICES: &[i32] = &[1, 2];
pub static CHROME_UNGUESSABLE_TOKEN: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_UNGUESSABLE_TOKEN_INDICES,
    sub_messages: None,
};
static LOCAL_SURFACE_ID_INDICES: &[i32] = &[1, 2, 3];
static LOCAL_SURFACE_ID_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, None, Some(&CHROME_UNGUESSABLE_TOKEN)];
pub static LOCAL_SURFACE_ID: MessageInfo = MessageInfo {
    accepted_field_ids: LOCAL_SURFACE_ID_INDICES,
    sub_messages: Some(LOCAL_SURFACE_ID_COMPLEX_MESSAGES),
};
static CHROME_GRAPHICS_PIPELINE_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 8, 9, 10];
static CHROME_GRAPHICS_PIPELINE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    Some(&FRAME_SINK_ID),
    None,
    Some(&LOCAL_SURFACE_ID),
    None,
    None,
    None,
    None,
    None,
];
pub static CHROME_GRAPHICS_PIPELINE: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_GRAPHICS_PIPELINE_INDICES,
    sub_messages: Some(CHROME_GRAPHICS_PIPELINE_COMPLEX_MESSAGES),
};
static CRAS_UNIFIED_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static CRAS_UNIFIED: MessageInfo = MessageInfo {
    accepted_field_ids: CRAS_UNIFIED_INDICES,
    sub_messages: None,
};
static LIBUNWINDSTACK_UNWINDER_INDICES: &[i32] = &[1, 2];
pub static LIBUNWINDSTACK_UNWINDER: MessageInfo = MessageInfo {
    accepted_field_ids: LIBUNWINDSTACK_UNWINDER_INDICES,
    sub_messages: None,
};
static EVENT_FRAME_VALUE_INDICES: &[i32] = &[1, 2];
pub static EVENT_FRAME_VALUE: MessageInfo = MessageInfo {
    accepted_field_ids: EVENT_FRAME_VALUE_INDICES,
    sub_messages: None,
};
static SCROLL_PREDICTOR_METRICS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
static SCROLL_PREDICTOR_METRICS_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    Some(&EVENT_FRAME_VALUE),
    Some(&EVENT_FRAME_VALUE),
    Some(&EVENT_FRAME_VALUE),
    None,
    None,
    None,
];
pub static SCROLL_PREDICTOR_METRICS: MessageInfo = MessageInfo {
    accepted_field_ids: SCROLL_PREDICTOR_METRICS_INDICES,
    sub_messages: Some(SCROLL_PREDICTOR_METRICS_COMPLEX_MESSAGES),
};
static PAGE_LOAD_INDICES: &[i32] = &[1];
pub static PAGE_LOAD: MessageInfo = MessageInfo {
    accepted_field_ids: PAGE_LOAD_INDICES,
    sub_messages: None,
};
static START_UP_INDICES: &[i32] = &[1, 3];
pub static START_UP: MessageInfo = MessageInfo {
    accepted_field_ids: START_UP_INDICES,
    sub_messages: None,
};
static WEB_CONTENT_INTERACTION_INDICES: &[i32] = &[1, 2];
pub static WEB_CONTENT_INTERACTION: MessageInfo = MessageInfo {
    accepted_field_ids: WEB_CONTENT_INTERACTION_INDICES,
    sub_messages: None,
};
static EVENT_FORWARDER_INDICES: &[i32] = &[1, 2, 5, 6, 7, 8, 9, 10];
pub static EVENT_FORWARDER: MessageInfo = MessageInfo {
    accepted_field_ids: EVENT_FORWARDER_INDICES,
    sub_messages: None,
};
static TOUCH_DISPOSITION_GESTURE_FILTER_INDICES: &[i32] = &[1];
pub static TOUCH_DISPOSITION_GESTURE_FILTER: MessageInfo = MessageInfo {
    accepted_field_ids: TOUCH_DISPOSITION_GESTURE_FILTER_INDICES,
    sub_messages: None,
};
static VIEW_CLASS_NAME_INDICES: &[i32] = &[1];
pub static VIEW_CLASS_NAME: MessageInfo = MessageInfo {
    accepted_field_ids: VIEW_CLASS_NAME_INDICES,
    sub_messages: None,
};
static ANIMATION_FRAME_TIMING_INFO_INDICES: &[i32] = &[1, 2, 3];
pub static ANIMATION_FRAME_TIMING_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: ANIMATION_FRAME_TIMING_INFO_INDICES,
    sub_messages: None,
};
static ANIMATION_FRAME_SCRIPT_TIMING_INFO_INDICES: &[i32] = &[1, 2, 3, 9, 10];
pub static ANIMATION_FRAME_SCRIPT_TIMING_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: ANIMATION_FRAME_SCRIPT_TIMING_INFO_INDICES,
    sub_messages: None,
};
static SCROLL_METRICS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
pub static SCROLL_METRICS: MessageInfo = MessageInfo {
    accepted_field_ids: SCROLL_METRICS_INDICES,
    sub_messages: None,
};
static BEGIN_FRAME_ID_INDICES: &[i32] = &[1, 2];
pub static BEGIN_FRAME_ID: MessageInfo = MessageInfo {
    accepted_field_ids: BEGIN_FRAME_ID_INDICES,
    sub_messages: None,
};
static MAIN_FRAME_PIPELINE_INDICES: &[i32] = &[1, 2, 3, 4, 5];
static MAIN_FRAME_PIPELINE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    Some(&BEGIN_FRAME_ID),
    None,
    Some(&BEGIN_FRAME_ID),
];
pub static MAIN_FRAME_PIPELINE: MessageInfo = MessageInfo {
    accepted_field_ids: MAIN_FRAME_PIPELINE_INDICES,
    sub_messages: Some(MAIN_FRAME_PIPELINE_COMPLEX_MESSAGES),
};
static COMPONENT_INFO_INDICES: &[i32] = &[1, 2];
pub static COMPONENT_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: COMPONENT_INFO_INDICES,
    sub_messages: None,
};
static CHROME_LATENCY_INFO2_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
static CHROME_LATENCY_INFO2_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    None,
    Some(&COMPONENT_INFO),
    None,
    None,
    None,
    None,
    None,
    None,
];
pub static CHROME_LATENCY_INFO2: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_LATENCY_INFO2_INDICES,
    sub_messages: Some(CHROME_LATENCY_INFO2_COMPLEX_MESSAGES),
};
static EVENT_TIMING_INDICES: &[i32] = &[1, 3, 4, 5, 6, 7, 8, 9];
pub static EVENT_TIMING: MessageInfo = MessageInfo {
    accepted_field_ids: EVENT_TIMING_INDICES,
    sub_messages: None,
};
static FRAME_TIMELINE_INDICES: &[i32] = &[1, 2, 3];
pub static FRAME_TIMELINE: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_TIMELINE_INDICES,
    sub_messages: None,
};
static ANDROID_CHOREOGRAPHER_FRAME_CALLBACK_DATA_INDICES: &[i32] = &[1, 2, 3, 4];
static ANDROID_CHOREOGRAPHER_FRAME_CALLBACK_DATA_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, Some(&FRAME_TIMELINE), None, Some(&FRAME_TIMELINE)];
pub static ANDROID_CHOREOGRAPHER_FRAME_CALLBACK_DATA: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_CHOREOGRAPHER_FRAME_CALLBACK_DATA_INDICES,
    sub_messages: Some(ANDROID_CHOREOGRAPHER_FRAME_CALLBACK_DATA_COMPLEX_MESSAGES),
};
static CURRENT_TASK_INDICES: &[i32] = &[1, 2];
pub static CURRENT_TASK: MessageInfo = MessageInfo {
    accepted_field_ids: CURRENT_TASK_INDICES,
    sub_messages: None,
};
static CHROME_FRAME_REPORTER2_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 17, 18];
pub static CHROME_FRAME_REPORTER2: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_FRAME_REPORTER2_INDICES,
    sub_messages: None,
};
static TOP_CONTROLS_OFFSET_INDICES: &[i32] = &[1, 2];
pub static TOP_CONTROLS_OFFSET: MessageInfo = MessageInfo {
    accepted_field_ids: TOP_CONTROLS_OFFSET_INDICES,
    sub_messages: None,
};
static INPUT_TRANSFER_HANDLER_INDICES: &[i32] = &[1, 2, 3, 4];
static INPUT_TRANSFER_HANDLER_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, None, None, Some(&TOP_CONTROLS_OFFSET)];
pub static INPUT_TRANSFER_HANDLER: MessageInfo = MessageInfo {
    accepted_field_ids: INPUT_TRANSFER_HANDLER_INDICES,
    sub_messages: Some(INPUT_TRANSFER_HANDLER_COMPLEX_MESSAGES),
};
static RESPONSE_INFO_INDICES: &[i32] = &[1, 2];
pub static RESPONSE_INFO: MessageInfo = MessageInfo {
    accepted_field_ids: RESPONSE_INFO_INDICES,
    sub_messages: None,
};
static MEMORY_DUMP_PROVIDER_INDICES: &[i32] = &[1];
pub static MEMORY_DUMP_PROVIDER: MessageInfo = MessageInfo {
    accepted_field_ids: MEMORY_DUMP_PROVIDER_INDICES,
    sub_messages: None,
};
static CHROME_ACCESSIBILITY_WIN_NOTIFY_WIN_EVENT_INDICES: &[i32] = &[1];
pub static CHROME_ACCESSIBILITY_WIN_NOTIFY_WIN_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_ACCESSIBILITY_WIN_NOTIFY_WIN_EVENT_INDICES,
    sub_messages: None,
};
static RESULT_INTERVAL_INDICES: &[i32] = &[1, 2];
pub static RESULT_INTERVAL: MessageInfo = MessageInfo {
    accepted_field_ids: RESULT_INTERVAL_INDICES,
    sub_messages: None,
};
static RESULT_INDICES: &[i32] = &[1, 2];
static RESULT_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[None, Some(&RESULT_INTERVAL)];
pub static RESULT: MessageInfo = MessageInfo {
    accepted_field_ids: RESULT_INDICES,
    sub_messages: Some(RESULT_COMPLEX_MESSAGES),
};
static FRAME_INTERVAL_DECIDER_INDICES: &[i32] = &[1, 2];
static FRAME_INTERVAL_DECIDER_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[Some(&RESULT), None];
pub static FRAME_INTERVAL_DECIDER: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_INTERVAL_DECIDER_INDICES,
    sub_messages: Some(FRAME_INTERVAL_DECIDER_COMPLEX_MESSAGES),
};
static BEGIN_FRAME_ARGS_V2_INDICES: &[i32] = &[4, 6];
pub static BEGIN_FRAME_ARGS_V2: MessageInfo = MessageInfo {
    accepted_field_ids: BEGIN_FRAME_ARGS_V2_INDICES,
    sub_messages: None,
};
static MAC_VOUCHER_RELEASE_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static MAC_VOUCHER_RELEASE: MessageInfo = MessageInfo {
    accepted_field_ids: MAC_VOUCHER_RELEASE_INDICES,
    sub_messages: None,
};
static ANDROID_VSYNC_INTERVAL_DECISION_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static ANDROID_VSYNC_INTERVAL_DECISION: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_VSYNC_INTERVAL_DECISION_INDICES,
    sub_messages: None,
};
static FRAME_DEADLINE_DECIDER_INDICES: &[i32] = &[1, 2];
static FRAME_DEADLINE_DECIDER_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[Some(&FRAME_TIMELINE), None];
pub static FRAME_DEADLINE_DECIDER: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_DEADLINE_DECIDER_INDICES,
    sub_messages: Some(FRAME_DEADLINE_DECIDER_COMPLEX_MESSAGES),
};
static MAC_VOUCHER_RELEASE_POOL_INDICES: &[i32] = &[1, 2];
pub static MAC_VOUCHER_RELEASE_POOL: MessageInfo = MessageInfo {
    accepted_field_ids: MAC_VOUCHER_RELEASE_POOL_INDICES,
    sub_messages: None,
};
static ANDROID_DEADLINE_DERIVED_INTERVAL_CALCULATION_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static ANDROID_DEADLINE_DERIVED_INTERVAL_CALCULATION: MessageInfo = MessageInfo {
    accepted_field_ids: ANDROID_DEADLINE_DERIVED_INTERVAL_CALCULATION_INDICES,
    sub_messages: None,
};
static TRACK_EVENT_INDICES: &[i32] = &[
    1, 2, 3, 5, 6, 9, 10, 11, 12, 16, 17, 22, 23, 24, 25, 26, 27, 28, 30, 31, 32, 33, 34, 35, 36,
    38, 39, 40, 41, 42, 43, 44, 47, 48, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1009, 1010,
    1011, 1012, 1013, 1014, 1015, 1016, 1017, 1018, 1019, 1020, 1021, 1022, 1023, 1024, 1025, 1028,
    1031, 1032, 1033, 1034, 1036, 1038, 1039, 1040, 1041, 1042, 1046, 1047, 1048, 1049, 1050, 1051,
    1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060, 1061, 1064, 1065, 1066, 1067, 1068, 1069,
    1070, 1071, 1075, 1076, 1077, 1078, 1079, 1080, 1081, 1082, 1083, 1084, 1085, 1087, 1088,
];
static TRACK_EVENT_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    None,
    None,
    Some(&TASK_EXECUTION),
    Some(&LEGACY_EVENT),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&CHROME_COMPOSITOR_SCHEDULER_STATE),
    Some(&CHROME_USER_EVENT),
    Some(&CHROME_KEYED_SERVICE),
    Some(&CHROME_LEGACY_IPC),
    Some(&CHROME_HISTOGRAM_SAMPLE),
    None,
    None,
    Some(&CHROME_FRAME_REPORTER),
    Some(&SOURCE_LOCATION),
    None,
    Some(&CHROME_MESSAGE_PUMP),
    None,
    Some(&CHROME_MOJO_EVENT_INFO),
    Some(&CHROME_APPLICATION_STATE_INFO),
    Some(&CHROME_RENDERER_SCHEDULER_STATE),
    Some(&CHROME_WINDOW_HANDLE_EVENT_INFO),
    None,
    Some(&CHROME_CONTENT_SETTINGS_EVENT_INFO),
    None,
    None,
    None,
    Some(&CHROME_MEMORY_PRESSURE_NOTIFICATION),
    Some(&CHROME_TASK_ANNOTATOR),
    Some(&CHROME_BROWSER_CONTEXT),
    Some(&CHROME_PROFILE_DESTROYER),
    Some(&CHROME_TASK_POSTED_TO_DISABLED_QUEUE),
    Some(&CHROME_TASK_GRAPH_RUNNER),
    Some(&CHROME_MESSAGE_PUMP_FOR_U_I),
    Some(&RENDER_FRAME_IMPL_DELETION),
    Some(&SHOULD_SWAP_BROWSING_INSTANCES_RESULT),
    Some(&FRAME_TREE_NODE_INFO),
    Some(&CHROME_HASHED_PERFORMANCE_MARK),
    Some(&RENDER_PROCESS_HOST),
    Some(&RENDER_PROCESS_HOST_CLEANUP),
    Some(&RENDER_PROCESS_HOST_LISTENER),
    Some(&CHILD_PROCESS_LAUNCHER_PRIORITY),
    Some(&RESOURCE_BUNDLE),
    Some(&CHROME_WEB_APP_BAD_NAVIGATE),
    Some(&CHROME_EXTENSION_ID),
    Some(&SITE_INSTANCE),
    Some(&RENDER_VIEW_HOST),
    Some(&RENDER_FRAME_PROXY_HOST),
    Some(&ANDROID_VIEW_DUMP),
    Some(&PARKABLE_STRING_COMPRESS_IN_BACKGROUND),
    Some(&PARKABLE_STRING_UNPARK),
    Some(&CHROME_SAMPLING_PROFILER_SAMPLE_COLLECTED),
    Some(&RENDER_FRAME_HOST),
    Some(&RENDERER_MAIN_THREAD_TASK_EXECUTION),
    Some(&EVENT_LATENCY),
    Some(&PROCESS_SINGLETON),
    Some(&SITE_INSTANCE_GROUP),
    None,
    Some(&ANDROID_I_P_C),
    Some(&CHROME_SQL_DIAGNOSTICS),
    Some(&SEQUENCE_MANAGER_TASK),
    Some(&ANDROID_TOOLBAR),
    Some(&ACTIVE_PROCESSES),
    Some(&TAB_SWITCH_MEASUREMENT),
    Some(&SCROLL_DELTAS),
    Some(&WIN_RENDER_AUDIO_FROM_SOURCE),
    Some(&MAC_A_U_H_A_L_STREAM),
    Some(&LINUX_ALSA_OUTPUT),
    Some(&LINUX_PULSE_OUTPUT),
    Some(&CHROME_GRAPHICS_PIPELINE),
    Some(&CRAS_UNIFIED),
    Some(&LIBUNWINDSTACK_UNWINDER),
    Some(&SCROLL_PREDICTOR_METRICS),
    Some(&PAGE_LOAD),
    Some(&START_UP),
    Some(&WEB_CONTENT_INTERACTION),
    Some(&EVENT_FORWARDER),
    Some(&TOUCH_DISPOSITION_GESTURE_FILTER),
    Some(&VIEW_CLASS_NAME),
    Some(&ANIMATION_FRAME_TIMING_INFO),
    Some(&ANIMATION_FRAME_SCRIPT_TIMING_INFO),
    Some(&SCROLL_METRICS),
    Some(&MAIN_FRAME_PIPELINE),
    Some(&CHROME_LATENCY_INFO2),
    Some(&EVENT_TIMING),
    Some(&ANDROID_CHOREOGRAPHER_FRAME_CALLBACK_DATA),
    Some(&CURRENT_TASK),
    Some(&CHROME_FRAME_REPORTER2),
    Some(&INPUT_TRANSFER_HANDLER),
    Some(&RESPONSE_INFO),
    Some(&SCROLL_JANK_V4_RESULT),
    Some(&MEMORY_DUMP_PROVIDER),
    Some(&CHROME_ACCESSIBILITY_WIN_NOTIFY_WIN_EVENT),
    Some(&FRAME_INTERVAL_DECIDER),
    Some(&BEGIN_FRAME_ARGS_V2),
    Some(&MAC_VOUCHER_RELEASE),
    Some(&ANDROID_VSYNC_INTERVAL_DECISION),
    Some(&FRAME_DEADLINE_DECIDER),
    Some(&MAC_VOUCHER_RELEASE_POOL),
    Some(&ANDROID_DEADLINE_DERIVED_INTERVAL_CALCULATION),
];
pub static TRACK_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: TRACK_EVENT_INDICES,
    sub_messages: Some(TRACK_EVENT_COMPLEX_MESSAGES),
};
static EVENT_CATEGORY_INDICES: &[i32] = &[1, 2];
pub static EVENT_CATEGORY: MessageInfo = MessageInfo {
    accepted_field_ids: EVENT_CATEGORY_INDICES,
    sub_messages: None,
};
static EVENT_NAME_INDICES: &[i32] = &[1, 2];
pub static EVENT_NAME: MessageInfo = MessageInfo {
    accepted_field_ids: EVENT_NAME_INDICES,
    sub_messages: None,
};
static INTERNED_STRING_INDICES: &[i32] = &[1, 2];
pub static INTERNED_STRING: MessageInfo = MessageInfo {
    accepted_field_ids: INTERNED_STRING_INDICES,
    sub_messages: None,
};
static FRAME_INDICES: &[i32] = &[1, 2, 3, 4];
pub static FRAME: MessageInfo = MessageInfo {
    accepted_field_ids: FRAME_INDICES,
    sub_messages: None,
};
static CALLSTACK_INDICES: &[i32] = &[1, 2];
pub static CALLSTACK: MessageInfo = MessageInfo {
    accepted_field_ids: CALLSTACK_INDICES,
    sub_messages: None,
};
static INTERNED_BUILD_ID_INDICES: &[i32] = &[1, 2];
pub static INTERNED_BUILD_ID: MessageInfo = MessageInfo {
    accepted_field_ids: INTERNED_BUILD_ID_INDICES,
    sub_messages: None,
};
static INTERNED_MAPPING_PATH_INDICES: &[i32] = &[1, 2];
pub static INTERNED_MAPPING_PATH: MessageInfo = MessageInfo {
    accepted_field_ids: INTERNED_MAPPING_PATH_INDICES,
    sub_messages: None,
};
static MAPPING_INDICES: &[i32] = &[1, 2, 3, 4, 5, 7];
pub static MAPPING: MessageInfo = MessageInfo {
    accepted_field_ids: MAPPING_INDICES,
    sub_messages: None,
};
static UNSYMBOLIZED_SOURCE_LOCATION_INDICES: &[i32] = &[1, 2, 3];
pub static UNSYMBOLIZED_SOURCE_LOCATION: MessageInfo = MessageInfo {
    accepted_field_ids: UNSYMBOLIZED_SOURCE_LOCATION_INDICES,
    sub_messages: None,
};
static INTERNED_DATA_INDICES: &[i32] = &[1, 2, 4, 5, 6, 7, 16, 17, 19, 28];
static INTERNED_DATA_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    Some(&EVENT_CATEGORY),
    Some(&EVENT_NAME),
    Some(&SOURCE_LOCATION),
    Some(&INTERNED_STRING),
    Some(&FRAME),
    Some(&CALLSTACK),
    Some(&INTERNED_BUILD_ID),
    Some(&INTERNED_MAPPING_PATH),
    Some(&MAPPING),
    Some(&UNSYMBOLIZED_SOURCE_LOCATION),
];
pub static INTERNED_DATA: MessageInfo = MessageInfo {
    accepted_field_ids: INTERNED_DATA_INDICES,
    sub_messages: Some(INTERNED_DATA_COMPLEX_MESSAGES),
};
static BUFFER_STATS_INDICES: &[i32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
];
pub static BUFFER_STATS: MessageInfo = MessageInfo {
    accepted_field_ids: BUFFER_STATS_INDICES,
    sub_messages: None,
};
static TRACE_STATS_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
static TRACE_STATS_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    Some(&BUFFER_STATS),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
];
pub static TRACE_STATS: MessageInfo = MessageInfo {
    accepted_field_ids: TRACE_STATS_INDICES,
    sub_messages: Some(TRACE_STATS_COMPLEX_MESSAGES),
};
static PROCESS_DESCRIPTOR_INDICES: &[i32] = &[1, 4, 5, 7];
pub static PROCESS_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: PROCESS_DESCRIPTOR_INDICES,
    sub_messages: None,
};
static THREAD_DESCRIPTOR_INDICES: &[i32] = &[1, 2, 4, 6, 7];
pub static THREAD_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: THREAD_DESCRIPTOR_INDICES,
    sub_messages: None,
};
static HISTOGRAM_RULE_INDICES: &[i32] = &[1, 2, 3];
pub static HISTOGRAM_RULE: MessageInfo = MessageInfo {
    accepted_field_ids: HISTOGRAM_RULE_INDICES,
    sub_messages: None,
};
static NAMED_RULE_INDICES: &[i32] = &[1, 2];
pub static NAMED_RULE: MessageInfo = MessageInfo {
    accepted_field_ids: NAMED_RULE_INDICES,
    sub_messages: None,
};
static TRIGGER_RULE_INDICES: &[i32] = &[1, 2, 3, 4];
static TRIGGER_RULE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[None, Some(&HISTOGRAM_RULE), Some(&NAMED_RULE), None];
pub static TRIGGER_RULE: MessageInfo = MessageInfo {
    accepted_field_ids: TRIGGER_RULE_INDICES,
    sub_messages: Some(TRIGGER_RULE_COMPLEX_MESSAGES),
};
static BACKGROUND_TRACING_METADATA_INDICES: &[i32] = &[1, 2, 3];
static BACKGROUND_TRACING_METADATA_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[Some(&TRIGGER_RULE), Some(&TRIGGER_RULE), None];
pub static BACKGROUND_TRACING_METADATA: MessageInfo = MessageInfo {
    accepted_field_ids: BACKGROUND_TRACING_METADATA_INDICES,
    sub_messages: Some(BACKGROUND_TRACING_METADATA_COMPLEX_MESSAGES),
};
static FINCH_HASH_INDICES: &[i32] = &[1, 2];
pub static FINCH_HASH: MessageInfo = MessageInfo {
    accepted_field_ids: FINCH_HASH_INDICES,
    sub_messages: None,
};
static CHROME_METADATA_PACKET_INDICES: &[i32] = &[1, 2, 3, 4, 6, 7, 8];
static CHROME_METADATA_PACKET_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    Some(&BACKGROUND_TRACING_METADATA),
    None,
    None,
    Some(&FINCH_HASH),
    None,
    None,
    None,
];
pub static CHROME_METADATA_PACKET: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_METADATA_PACKET_INDICES,
    sub_messages: Some(CHROME_METADATA_PACKET_COMPLEX_MESSAGES),
};
static STREAMING_PROFILE_PACKET_INDICES: &[i32] = &[1, 2, 3];
pub static STREAMING_PROFILE_PACKET: MessageInfo = MessageInfo {
    accepted_field_ids: STREAMING_PROFILE_PACKET_INDICES,
    sub_messages: None,
};
static HEAP_GRAPH_OBJECT_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static HEAP_GRAPH_OBJECT: MessageInfo = MessageInfo {
    accepted_field_ids: HEAP_GRAPH_OBJECT_INDICES,
    sub_messages: None,
};
static INTERNED_HEAP_GRAPH_OBJECT_TYPES_INDICES: &[i32] = &[1, 2];
pub static INTERNED_HEAP_GRAPH_OBJECT_TYPES: MessageInfo = MessageInfo {
    accepted_field_ids: INTERNED_HEAP_GRAPH_OBJECT_TYPES_INDICES,
    sub_messages: None,
};
static INTERNED_HEAP_GRAPH_REFERENCE_FIELD_NAMES_INDICES: &[i32] = &[1, 2];
pub static INTERNED_HEAP_GRAPH_REFERENCE_FIELD_NAMES: MessageInfo = MessageInfo {
    accepted_field_ids: INTERNED_HEAP_GRAPH_REFERENCE_FIELD_NAMES_INDICES,
    sub_messages: None,
};
static HEAP_GRAPH_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
static HEAP_GRAPH_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    Some(&HEAP_GRAPH_OBJECT),
    Some(&INTERNED_HEAP_GRAPH_OBJECT_TYPES),
    Some(&INTERNED_HEAP_GRAPH_REFERENCE_FIELD_NAMES),
    None,
    None,
];
pub static HEAP_GRAPH: MessageInfo = MessageInfo {
    accepted_field_ids: HEAP_GRAPH_INDICES,
    sub_messages: Some(HEAP_GRAPH_COMPLEX_MESSAGES),
};
static TRACK_EVENT_DEFAULTS_INDICES: &[i32] = &[11, 31];
pub static TRACK_EVENT_DEFAULTS: MessageInfo = MessageInfo {
    accepted_field_ids: TRACK_EVENT_DEFAULTS_INDICES,
    sub_messages: None,
};
static TRACE_PACKET_DEFAULTS_INDICES: &[i32] = &[11, 58];
static TRACE_PACKET_DEFAULTS_COMPLEX_MESSAGES: &[Option<&MessageInfo>] =
    &[Some(&TRACK_EVENT_DEFAULTS), None];
pub static TRACE_PACKET_DEFAULTS: MessageInfo = MessageInfo {
    accepted_field_ids: TRACE_PACKET_DEFAULTS_INDICES,
    sub_messages: Some(TRACE_PACKET_DEFAULTS_COMPLEX_MESSAGES),
};
static CHROME_PROCESS_DESCRIPTOR_INDICES: &[i32] = &[1, 2, 3, 5];
pub static CHROME_PROCESS_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_PROCESS_DESCRIPTOR_INDICES,
    sub_messages: None,
};
static CHROME_THREAD_DESCRIPTOR_INDICES: &[i32] = &[1, 2];
pub static CHROME_THREAD_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_THREAD_DESCRIPTOR_INDICES,
    sub_messages: None,
};
static COUNTER_DESCRIPTOR_INDICES: &[i32] = &[1, 3, 4, 5];
pub static COUNTER_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: COUNTER_DESCRIPTOR_INDICES,
    sub_messages: None,
};
static STATE_DESCRIPTOR_INDICES: &[i32] = &[];
pub static STATE_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: STATE_DESCRIPTOR_INDICES,
    sub_messages: None,
};
static TRACK_DESCRIPTOR_INDICES: &[i32] = &[1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 15, 17, 18];
static TRACK_DESCRIPTOR_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    Some(&PROCESS_DESCRIPTOR),
    Some(&THREAD_DESCRIPTOR),
    None,
    Some(&CHROME_PROCESS_DESCRIPTOR),
    Some(&CHROME_THREAD_DESCRIPTOR),
    Some(&COUNTER_DESCRIPTOR),
    None,
    None,
    None,
    None,
    None,
    None,
    Some(&STATE_DESCRIPTOR),
];
pub static TRACK_DESCRIPTOR: MessageInfo = MessageInfo {
    accepted_field_ids: TRACK_DESCRIPTOR_INDICES,
    sub_messages: Some(TRACK_DESCRIPTOR_COMPLEX_MESSAGES),
};
static TRACE_UUID_INDICES: &[i32] = &[1, 2];
pub static TRACE_UUID: MessageInfo = MessageInfo {
    accepted_field_ids: TRACE_UUID_INDICES,
    sub_messages: None,
};
static C_SWITCH_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 9, 10, 11, 12, 13];
pub static C_SWITCH_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: C_SWITCH_ETW_EVENT_INDICES,
    sub_messages: None,
};
static READY_THREAD_ETW_EVENT_INDICES: &[i32] = &[1, 3, 5, 6];
pub static READY_THREAD_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: READY_THREAD_ETW_EVENT_INDICES,
    sub_messages: None,
};
static MEM_INFO_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
pub static MEM_INFO_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: MEM_INFO_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_CREATE_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6];
pub static FILE_IO_CREATE_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_CREATE_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_DIR_ENUM_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 9];
pub static FILE_IO_DIR_ENUM_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_DIR_ENUM_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_INFO_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7];
pub static FILE_IO_INFO_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_INFO_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_READ_WRITE_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8];
pub static FILE_IO_READ_WRITE_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_READ_WRITE_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_SIMPLE_OP_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5];
pub static FILE_IO_SIMPLE_OP_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_SIMPLE_OP_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_OP_END_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3];
pub static FILE_IO_OP_END_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_OP_END_ETW_EVENT_INDICES,
    sub_messages: None,
};
static FILE_IO_PATH_OPERATION_ETW_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 8];
pub static FILE_IO_PATH_OPERATION_ETW_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: FILE_IO_PATH_OPERATION_ETW_EVENT_INDICES,
    sub_messages: None,
};
static ETW_TRACE_EVENT_INDICES: &[i32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14];
static ETW_TRACE_EVENT_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    None,
    Some(&C_SWITCH_ETW_EVENT),
    Some(&READY_THREAD_ETW_EVENT),
    None,
    None,
    Some(&MEM_INFO_ETW_EVENT),
    Some(&FILE_IO_CREATE_ETW_EVENT),
    Some(&FILE_IO_DIR_ENUM_ETW_EVENT),
    Some(&FILE_IO_INFO_ETW_EVENT),
    Some(&FILE_IO_READ_WRITE_ETW_EVENT),
    Some(&FILE_IO_SIMPLE_OP_ETW_EVENT),
    Some(&FILE_IO_OP_END_ETW_EVENT),
    Some(&FILE_IO_PATH_OPERATION_ETW_EVENT),
];
pub static ETW_TRACE_EVENT: MessageInfo = MessageInfo {
    accepted_field_ids: ETW_TRACE_EVENT_INDICES,
    sub_messages: Some(ETW_TRACE_EVENT_COMPLEX_MESSAGES),
};
static ETW_TRACE_EVENT_BUNDLE_INDICES: &[i32] = &[2];
static ETW_TRACE_EVENT_BUNDLE_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[Some(&ETW_TRACE_EVENT)];
pub static ETW_TRACE_EVENT_BUNDLE: MessageInfo = MessageInfo {
    accepted_field_ids: ETW_TRACE_EVENT_BUNDLE_INDICES,
    sub_messages: Some(ETW_TRACE_EVENT_BUNDLE_COMPLEX_MESSAGES),
};
static CHROME_TRIGGER_INDICES: &[i32] = &[2, 3];
pub static CHROME_TRIGGER: MessageInfo = MessageInfo {
    accepted_field_ids: CHROME_TRIGGER_INDICES,
    sub_messages: None,
};
static TRACE_PACKET_INDICES: &[i32] = &[
    6, 8, 10, 11, 12, 13, 35, 36, 41, 42, 43, 44, 51, 54, 56, 58, 59, 60, 87, 89, 95, 109,
];
static TRACE_PACKET_COMPLEX_MESSAGES: &[Option<&MessageInfo>] = &[
    Some(&CLOCK_SNAPSHOT),
    None,
    None,
    Some(&TRACK_EVENT),
    Some(&INTERNED_DATA),
    None,
    Some(&TRACE_STATS),
    None,
    None,
    None,
    Some(&PROCESS_DESCRIPTOR),
    Some(&THREAD_DESCRIPTOR),
    Some(&CHROME_METADATA_PACKET),
    Some(&STREAMING_PROFILE_PACKET),
    Some(&HEAP_GRAPH),
    None,
    Some(&TRACE_PACKET_DEFAULTS),
    Some(&TRACK_DESCRIPTOR),
    None,
    Some(&TRACE_UUID),
    Some(&ETW_TRACE_EVENT_BUNDLE),
    Some(&CHROME_TRIGGER),
];
pub static TRACE_PACKET: MessageInfo = MessageInfo {
    accepted_field_ids: TRACE_PACKET_INDICES,
    sub_messages: Some(TRACE_PACKET_COMPLEX_MESSAGES),
};
