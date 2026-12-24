// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of media/formats/webm/webm_projection_parser_unittest.cc.
//!
//! The C++ tests reach the projection parser through WebMVideoClient, which is
//! not ported. These tests call the projection parser's client methods
//! directly. The MediaLog expectations are not ported, so each test checks the
//! return value of the call that the C++ test logs for.

use webm_parser::constants::{
    ID_PRIMARY_B_CHROMATICITY_X, ID_PROJECTION, ID_PROJECTION_POSE_ROLL, ID_PROJECTION_POSE_YAW,
    ID_PROJECTION_PRIVATE, ID_PROJECTION_TYPE,
};
use webm_parser::{VideoProjectionType, VideoRotation, WebMParserClient, WebMProjectionParser};

const EQUIRECT_PRIVATE_DATA: [u8; 16] = [
    0x00, 0x00, 0x00, 0x00, // top
    0x00, 0x00, 0x00, 0x00, // bottom
    0x00, 0x00, 0x00, 0x00, // left
    0x00, 0x00, 0x00, 0x00, // right
];

const EQUIRECT_180_PRIVATE_DATA: [u8; 16] = [
    0x00, 0x00, 0x00, 0x00, // top
    0x00, 0x00, 0x00, 0x00, // bottom
    0x30, 0x00, 0x00, 0x00, // left
    0x30, 0x00, 0x00, 0x00, // right
];

#[test]
fn unexpected_int() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_uint(ID_PRIMARY_B_CHROMATICITY_X, 1));
}

#[test]
fn unexpected_float() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_float(ID_PRIMARY_B_CHROMATICITY_X, 0.0));
}

#[test]
fn invalid_projection_type() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_uint(ID_PROJECTION_TYPE, 4));
}

#[test]
fn multiple_projection_type() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(!parser.on_uint(ID_PROJECTION_TYPE, 1));
}

#[test]
fn invalid_projection_yaw() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_float(ID_PROJECTION_POSE_YAW, 181.0));
}

#[test]
fn invalid_projection_roll() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_float(ID_PROJECTION_POSE_ROLL, 181.0));
}

#[test]
fn multiple_projection_yaw() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 180.0));
    assert!(!parser.on_float(ID_PROJECTION_POSE_YAW, 180.0));
}

#[test]
fn multiple_projection_roll() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 180.0));
    assert!(!parser.on_float(ID_PROJECTION_POSE_ROLL, 180.0));
}

#[test]
fn missing_projection_type() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_list_end(ID_PROJECTION));
}

#[test]
fn partial_projection_pose() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 90.0));
    assert!(parser.on_list_end(ID_PROJECTION));

    assert_eq!(parser.projection_type(), VideoProjectionType::Equirect360);
    let transform = parser.video_transformation();
    assert_eq!(transform.rotation, VideoRotation::Rotate0);
    assert!(!transform.mirrored);
}

#[test]
fn projection_private_unexpected_id() {
    let mut parser = WebMProjectionParser::new();
    assert!(!parser.on_binary(ID_PRIMARY_B_CHROMATICITY_X, &[0]));
}

#[test]
fn projection_private_rectangular() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 0));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
    // ProjectionPrivate must not be present for rectangular video.
    assert!(!parser.on_list_end(ID_PROJECTION));
    assert_eq!(parser.projection_type(), VideoProjectionType::None);
}

#[test]
fn projection_private_invalid_size() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    let data = [
        0x00, 0x00, 0x00, 0x00, // top
        0x00, 0x00, 0x00, 0x00, // bottom
        0x00, 0x00, // left (incomplete)
    ];
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &data));
    // The size is neither 16 nor 20 bytes, so the list end is rejected.
    assert!(!parser.on_list_end(ID_PROJECTION));
}

#[test]
fn multiple_projection_private() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
    assert!(!parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
}

#[test]
fn projection_private_equirect_360() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
    assert!(parser.on_list_end(ID_PROJECTION));
    assert_eq!(parser.projection_type(), VideoProjectionType::Equirect360);
}

#[test]
fn projection_private_equirect_180() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_180_PRIVATE_DATA));
    assert!(parser.on_list_end(ID_PROJECTION));
    assert_eq!(parser.projection_type(), VideoProjectionType::Equirect180);
}

#[test]
fn projection_private_before_projection_type() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    assert!(parser.on_list_end(ID_PROJECTION));
    assert_eq!(parser.projection_type(), VideoProjectionType::Equirect360);
}

#[test]
fn projection_type_before_projection_private() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_PRIVATE_DATA));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    assert!(parser.on_list_end(ID_PROJECTION));
    assert_eq!(parser.projection_type(), VideoProjectionType::Equirect360);
}

#[test]
fn projection_private_180_before_projection_type() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_binary(ID_PROJECTION_PRIVATE, &EQUIRECT_180_PRIVATE_DATA));
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    assert!(parser.on_list_end(ID_PROJECTION));
    assert_eq!(parser.projection_type(), VideoProjectionType::Equirect180);
}

#[test]
fn projection_private_missing_equirect() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 1));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    // ProjectionPrivate is required for equirectangular video.
    assert!(!parser.on_list_end(ID_PROJECTION));
}

#[test]
fn projection_private_missing_cubemap() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 2));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    // ProjectionPrivate is required for cubemap video.
    assert!(!parser.on_list_end(ID_PROJECTION));
}

#[test]
fn projection_private_missing_mesh() {
    let mut parser = WebMProjectionParser::new();
    assert!(parser.on_uint(ID_PROJECTION_TYPE, 3));
    assert!(parser.on_float(ID_PROJECTION_POSE_YAW, 0.0));
    assert!(parser.on_float(ID_PROJECTION_POSE_ROLL, 0.0));
    // ProjectionPrivate is required for mesh video.
    assert!(!parser.on_list_end(ID_PROJECTION));
}
