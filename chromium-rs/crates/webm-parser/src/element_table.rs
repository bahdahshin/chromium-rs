// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Generated from media/formats/webm/webm_parser.cc element tables.

use crate::constants::*;
use crate::parser::{ElementIdInfo, ElementKind, ListElementInfo};

pub(crate) static EBML_HEADER_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_EBML_VERSION,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_EBML_READ_VERSION,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_EBML_MAX_ID_LENGTH,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_EBML_MAX_SIZE_LENGTH,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_DOC_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_DOC_TYPE_VERSION,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_DOC_TYPE_READ_VERSION,
    },
];

pub(crate) static SEGMENT_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_SEEK_HEAD,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_INFO,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CLUSTER,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_TRACKS,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CUES,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_ATTACHMENTS,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CHAPTERS,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_TAGS,
    },
];

pub(crate) static SEEK_HEAD_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_SEEK,
}];

pub(crate) static SEEK_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_SEEK_ID,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_SEEK_POSITION,
    },
];

pub(crate) static INFO_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_SEGMENT_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_SEGMENT_FILENAME,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_PREV_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_PREV_FILENAME,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_NEXT_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_NEXT_FILENAME,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_SEGMENT_FAMILY,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_TRANSLATE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TIMECODE_SCALE,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_DURATION,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_DATE_UTC,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_TITLE,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_MUXING_APP,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_WRITING_APP,
    },
];

pub(crate) static CHAPTER_TRANSLATE_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_TRANSLATE_EDITION_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_TRANSLATE_CODEC,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_TRANSLATE_ID,
    },
];

pub(crate) static CLUSTER_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_SIMPLE_BLOCK,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TIMECODE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_SILENT_TRACKS,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_POSITION,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PREV_SIZE,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_BLOCK_GROUP,
    },
];

pub(crate) static SILENT_TRACKS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_SILENT_TRACK_NUMBER,
}];

pub(crate) static BLOCK_GROUP_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_BLOCK,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_BLOCK_ADDITIONS,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_BLOCK_DURATION,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_REFERENCE_PRIORITY,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_REFERENCE_BLOCK,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CODEC_STATE,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_DISCARD_PADDING,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_SLICES,
    },
];

pub(crate) static BLOCK_ADDITIONS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_BLOCK_MORE,
}];

pub(crate) static BLOCK_MORE_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_BLOCK_ADD_ID,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_BLOCK_ADDITIONAL,
    },
];

pub(crate) static SLICES_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_TIME_SLICE,
}];

pub(crate) static TIME_SLICE_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_LACE_NUMBER,
}];

pub(crate) static TRACKS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_TRACK_ENTRY,
}];

pub(crate) static TRACK_ENTRY_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TRACK_NUMBER,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_TRACK_UID,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TRACK_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_FLAG_ENABLED,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_FLAG_DEFAULT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_FLAG_FORCED,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_FLAG_LACING,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_MIN_CACHE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_MAX_CACHE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_DEFAULT_DURATION,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_TIMECODE_SCALE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_MAX_BLOCK_ADDITION_ID,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_NAME,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_LANGUAGE,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_CODEC_ID,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_CODEC_PRIVATE,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_CODEC_NAME,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_ATTACHMENT_LINK,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CODEC_DECODE_ALL,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_OVERLAY,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CODEC_DELAY,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_SEEK_PRE_ROLL,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_TRANSLATE,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_VIDEO,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_AUDIO,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_OPERATION,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CONTENT_ENCODINGS,
    },
];

pub(crate) static TRACK_TRANSLATE_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_TRANSLATE_EDITION_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_TRANSLATE_CODEC,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_TRANSLATE_TRACK_ID,
    },
];

pub(crate) static VIDEO_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_FLAG_INTERLACED,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_STEREO_MODE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_ALPHA_MODE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PIXEL_WIDTH,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PIXEL_HEIGHT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PIXEL_CROP_BOTTOM,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PIXEL_CROP_TOP,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PIXEL_CROP_LEFT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PIXEL_CROP_RIGHT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_DISPLAY_WIDTH,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_DISPLAY_HEIGHT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_DISPLAY_UNIT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_ASPECT_RATIO_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_COLOR_SPACE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_FRAME_RATE,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_COLOUR,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_PROJECTION,
    },
];

pub(crate) static COLOUR_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_MATRIX_COEFFICIENTS,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_BITS_PER_CHANNEL,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHROMA_SUBSAMPLING_HORZ,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHROMA_SUBSAMPLING_VERT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CB_SUBSAMPLING_HORZ,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CB_SUBSAMPLING_VERT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHROMA_SITING_HORZ,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHROMA_SITING_VERT,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_RANGE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TRANSFER_CHARACTERISTICS,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PRIMARIES,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_MAX_CLL,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_MAX_FALL,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_COLOR_VOLUME_METADATA,
    },
];

pub(crate) static COLOR_VOLUME_METADATA_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PRIMARY_R_CHROMATICITY_X,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PRIMARY_R_CHROMATICITY_Y,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PRIMARY_G_CHROMATICITY_X,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PRIMARY_G_CHROMATICITY_Y,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PRIMARY_B_CHROMATICITY_X,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PRIMARY_B_CHROMATICITY_Y,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_WHITE_POINT_CHROMATICITY_X,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_WHITE_POINT_CHROMATICITY_Y,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_LUMINANCE_MAX,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_LUMINANCE_MIN,
    },
];

pub(crate) static PROJECTION_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_PROJECTION_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_PROJECTION_PRIVATE,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PROJECTION_POSE_YAW,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_PROJECTION_POSE_PITCH,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_PROJECTION_POSE_ROLL,
    },
];

pub(crate) static AUDIO_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_SAMPLING_FREQUENCY,
    },
    ElementIdInfo {
        kind: ElementKind::Float,
        id: ID_OUTPUT_SAMPLING_FREQUENCY,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHANNELS,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_BIT_DEPTH,
    },
];

pub(crate) static TRACK_OPERATION_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_COMBINE_PLANES,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_JOIN_BLOCKS,
    },
];

pub(crate) static TRACK_COMBINE_PLANES_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_TRACK_PLANE,
}];

pub(crate) static TRACK_PLANE_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_PLANE_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TRACK_PLANE_TYPE,
    },
];

pub(crate) static JOIN_BLOCKS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_TRACK_JOIN_UID,
}];

pub(crate) static CONTENT_ENCODINGS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_CONTENT_ENCODING,
}];

pub(crate) static CONTENT_ENCODING_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CONTENT_ENCODING_ORDER,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CONTENT_ENCODING_SCOPE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CONTENT_ENCODING_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_COMPRESSION,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CONTENT_ENCRYPTION,
    },
];

pub(crate) static CONTENT_COMPRESSION_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_COMP_ALGO,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_COMP_SETTINGS,
    },
];

pub(crate) static CONTENT_ENCRYPTION_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CONTENT_ENC_AES_SETTINGS,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CONTENT_ENC_ALGO,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_CONTENT_ENC_KEY_ID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_SIGNATURE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_SIG_KEY_ID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_SIG_ALGO,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CONTENT_SIG_HASH_ALGO,
    },
];

pub(crate) static CONTENT_ENC_AES_SETTINGS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::UInt,
    id: ID_AES_SETTINGS_CIPHER_MODE,
}];

pub(crate) static CUES_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_CUE_POINT,
}];

pub(crate) static CUE_POINT_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CUE_TIME,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CUE_TRACK_POSITIONS,
    },
];

pub(crate) static CUE_TRACK_POSITIONS_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CUE_TRACK,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CUE_CLUSTER_POSITION,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CUE_BLOCK_NUMBER,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CUE_CODEC_STATE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CUE_REFERENCE,
    },
];

pub(crate) static CUE_REFERENCE_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_CUE_REF_TIME,
}];

pub(crate) static ATTACHMENTS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_ATTACHED_FILE,
}];

pub(crate) static ATTACHED_FILE_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_FILE_DESCRIPTION,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_FILE_NAME,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_FILE_MIME_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_FILE_DATA,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_FILE_UID,
    },
];

pub(crate) static CHAPTERS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_EDITION_ENTRY,
}];

pub(crate) static EDITION_ENTRY_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_EDITION_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_EDITION_FLAG_HIDDEN,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_EDITION_FLAG_DEFAULT,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_EDITION_FLAG_ORDERED,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CHAPTER_ATOM,
    },
];

pub(crate) static CHAPTER_ATOM_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHAPTER_UID,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHAPTER_TIME_START,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_CHAPTER_TIME_END,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_FLAG_HIDDEN,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_FLAG_ENABLED,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_SEGMENT_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_SEGMENT_EDITION_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_PHYSICAL_EQUIV,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAPTER_TRACK,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_CHAPTER_DISPLAY,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAP_PROCESS,
    },
];

pub(crate) static CHAPTER_TRACK_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::Skip,
    id: ID_CHAPTER_TRACK_NUMBER,
}];

pub(crate) static CHAPTER_DISPLAY_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_CHAP_STRING,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_CHAP_LANGUAGE,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_CHAP_COUNTRY,
    },
];

pub(crate) static CHAP_PROCESS_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAP_PROCESS_CODEC_ID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAP_PROCESS_PRIVATE,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAP_PROCESS_COMMAND,
    },
];

pub(crate) static CHAP_PROCESS_COMMAND_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAP_PROCESS_TIME,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_CHAP_PROCESS_DATA,
    },
];

pub(crate) static TAGS_IDS: &[ElementIdInfo] = &[ElementIdInfo {
    kind: ElementKind::List,
    id: ID_TAG,
}];

pub(crate) static TAG_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_TARGETS,
    },
    ElementIdInfo {
        kind: ElementKind::List,
        id: ID_SIMPLE_TAG,
    },
];

pub(crate) static TARGETS_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TARGET_TYPE_VALUE,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_TARGET_TYPE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TAG_TRACK_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TAG_EDITION_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TAG_CHAPTER_UID,
    },
    ElementIdInfo {
        kind: ElementKind::Skip,
        id: ID_TAG_ATTACHMENT_UID,
    },
];

pub(crate) static SIMPLE_TAG_IDS: &[ElementIdInfo] = &[
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_TAG_NAME,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_TAG_LANGUAGE,
    },
    ElementIdInfo {
        kind: ElementKind::UInt,
        id: ID_TAG_DEFAULT,
    },
    ElementIdInfo {
        kind: ElementKind::Str,
        id: ID_TAG_STRING,
    },
    ElementIdInfo {
        kind: ElementKind::Binary,
        id: ID_TAG_BINARY,
    },
];

pub(crate) static LIST_ELEMENT_INFO: &[ListElementInfo] = &[
    ListElementInfo {
        id: ID_CLUSTER,
        level: 1,
        ids: CLUSTER_IDS,
    },
    ListElementInfo {
        id: ID_EBML_HEADER,
        level: 0,
        ids: EBML_HEADER_IDS,
    },
    ListElementInfo {
        id: ID_SEGMENT,
        level: 0,
        ids: SEGMENT_IDS,
    },
    ListElementInfo {
        id: ID_SEEK_HEAD,
        level: 1,
        ids: SEEK_HEAD_IDS,
    },
    ListElementInfo {
        id: ID_SEEK,
        level: 2,
        ids: SEEK_IDS,
    },
    ListElementInfo {
        id: ID_INFO,
        level: 1,
        ids: INFO_IDS,
    },
    ListElementInfo {
        id: ID_CHAPTER_TRANSLATE,
        level: 2,
        ids: CHAPTER_TRANSLATE_IDS,
    },
    ListElementInfo {
        id: ID_SILENT_TRACKS,
        level: 2,
        ids: SILENT_TRACKS_IDS,
    },
    ListElementInfo {
        id: ID_BLOCK_GROUP,
        level: 2,
        ids: BLOCK_GROUP_IDS,
    },
    ListElementInfo {
        id: ID_BLOCK_ADDITIONS,
        level: 3,
        ids: BLOCK_ADDITIONS_IDS,
    },
    ListElementInfo {
        id: ID_BLOCK_MORE,
        level: 4,
        ids: BLOCK_MORE_IDS,
    },
    ListElementInfo {
        id: ID_SLICES,
        level: 3,
        ids: SLICES_IDS,
    },
    ListElementInfo {
        id: ID_TIME_SLICE,
        level: 4,
        ids: TIME_SLICE_IDS,
    },
    ListElementInfo {
        id: ID_TRACKS,
        level: 1,
        ids: TRACKS_IDS,
    },
    ListElementInfo {
        id: ID_TRACK_ENTRY,
        level: 2,
        ids: TRACK_ENTRY_IDS,
    },
    ListElementInfo {
        id: ID_TRACK_TRANSLATE,
        level: 3,
        ids: TRACK_TRANSLATE_IDS,
    },
    ListElementInfo {
        id: ID_VIDEO,
        level: 3,
        ids: VIDEO_IDS,
    },
    ListElementInfo {
        id: ID_AUDIO,
        level: 3,
        ids: AUDIO_IDS,
    },
    ListElementInfo {
        id: ID_TRACK_OPERATION,
        level: 3,
        ids: TRACK_OPERATION_IDS,
    },
    ListElementInfo {
        id: ID_TRACK_COMBINE_PLANES,
        level: 4,
        ids: TRACK_COMBINE_PLANES_IDS,
    },
    ListElementInfo {
        id: ID_TRACK_PLANE,
        level: 5,
        ids: TRACK_PLANE_IDS,
    },
    ListElementInfo {
        id: ID_JOIN_BLOCKS,
        level: 4,
        ids: JOIN_BLOCKS_IDS,
    },
    ListElementInfo {
        id: ID_CONTENT_ENCODINGS,
        level: 3,
        ids: CONTENT_ENCODINGS_IDS,
    },
    ListElementInfo {
        id: ID_CONTENT_ENCODING,
        level: 4,
        ids: CONTENT_ENCODING_IDS,
    },
    ListElementInfo {
        id: ID_CONTENT_COMPRESSION,
        level: 5,
        ids: CONTENT_COMPRESSION_IDS,
    },
    ListElementInfo {
        id: ID_CONTENT_ENCRYPTION,
        level: 5,
        ids: CONTENT_ENCRYPTION_IDS,
    },
    ListElementInfo {
        id: ID_CONTENT_ENC_AES_SETTINGS,
        level: 6,
        ids: CONTENT_ENC_AES_SETTINGS_IDS,
    },
    ListElementInfo {
        id: ID_CUES,
        level: 1,
        ids: CUES_IDS,
    },
    ListElementInfo {
        id: ID_CUE_POINT,
        level: 2,
        ids: CUE_POINT_IDS,
    },
    ListElementInfo {
        id: ID_CUE_TRACK_POSITIONS,
        level: 3,
        ids: CUE_TRACK_POSITIONS_IDS,
    },
    ListElementInfo {
        id: ID_CUE_REFERENCE,
        level: 4,
        ids: CUE_REFERENCE_IDS,
    },
    ListElementInfo {
        id: ID_ATTACHMENTS,
        level: 1,
        ids: ATTACHMENTS_IDS,
    },
    ListElementInfo {
        id: ID_ATTACHED_FILE,
        level: 2,
        ids: ATTACHED_FILE_IDS,
    },
    ListElementInfo {
        id: ID_CHAPTERS,
        level: 1,
        ids: CHAPTERS_IDS,
    },
    ListElementInfo {
        id: ID_EDITION_ENTRY,
        level: 2,
        ids: EDITION_ENTRY_IDS,
    },
    ListElementInfo {
        id: ID_CHAPTER_ATOM,
        level: 3,
        ids: CHAPTER_ATOM_IDS,
    },
    ListElementInfo {
        id: ID_CHAPTER_TRACK,
        level: 4,
        ids: CHAPTER_TRACK_IDS,
    },
    ListElementInfo {
        id: ID_CHAPTER_DISPLAY,
        level: 4,
        ids: CHAPTER_DISPLAY_IDS,
    },
    ListElementInfo {
        id: ID_CHAP_PROCESS,
        level: 4,
        ids: CHAP_PROCESS_IDS,
    },
    ListElementInfo {
        id: ID_CHAP_PROCESS_COMMAND,
        level: 5,
        ids: CHAP_PROCESS_COMMAND_IDS,
    },
    ListElementInfo {
        id: ID_TAGS,
        level: 1,
        ids: TAGS_IDS,
    },
    ListElementInfo {
        id: ID_TAG,
        level: 2,
        ids: TAG_IDS,
    },
    ListElementInfo {
        id: ID_TARGETS,
        level: 3,
        ids: TARGETS_IDS,
    },
    ListElementInfo {
        id: ID_SIMPLE_TAG,
        level: 3,
        ids: SIMPLE_TAG_IDS,
    },
    ListElementInfo {
        id: ID_COLOUR,
        level: 4,
        ids: COLOUR_IDS,
    },
    ListElementInfo {
        id: ID_COLOR_VOLUME_METADATA,
        level: 5,
        ids: COLOR_VOLUME_METADATA_IDS,
    },
    ListElementInfo {
        id: ID_PROJECTION,
        level: 4,
        ids: PROJECTION_IDS,
    },
];
