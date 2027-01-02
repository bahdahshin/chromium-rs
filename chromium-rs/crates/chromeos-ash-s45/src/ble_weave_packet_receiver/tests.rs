// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `ble_weave_packet_receiver_unittest.cc`.

use chromeos_ash_s43::ble_weave_defines::{
    ReasonForClose, BYTE_DEFAULT_MAX_PACKET_SIZE, BYTE_SELECT_MAX_PACKET_SIZE, BYTE_WEAVE_VERSION,
    EMPTY_UPPER_BYTE,
};

use super::*;

const CLOSE_WITHOUT_ERROR: u8 = 0;

// uWeave header: 1--- ---- type = 1 (control), -000 ---- counter = 0,
// ---- 0000 command = 0 (request).
const CONTROL_REQUEST_HEADER: u8 = 0x80;
// uWeave header: 1--- ---- type = 1 (control), -000 ---- counter = 0,
// ---- 0001 command = 1 (response).
const CONTROL_RESPONSE_HEADER: u8 = 0x81;

fn server() -> BluetoothLowEnergyWeavePacketReceiver {
    BluetoothLowEnergyWeavePacketReceiver::new(ReceiverType::Server)
}

fn client() -> BluetoothLowEnergyWeavePacketReceiver {
    BluetoothLowEnergyWeavePacketReceiver::new(ReceiverType::Client)
}

/// A connection request with the given version range and packet size.
fn request(min_version: u8, max_version: u8, packet_size: u8) -> Vec<u8> {
    vec![
        CONTROL_REQUEST_HEADER,
        EMPTY_UPPER_BYTE,
        min_version,
        EMPTY_UPPER_BYTE,
        max_version,
        EMPTY_UPPER_BYTE,
        packet_size,
    ]
}

/// The usual connection request of a server: version 1, packet size selected by
/// the server.
fn standard_request() -> Vec<u8> {
    request(
        BYTE_WEAVE_VERSION,
        BYTE_WEAVE_VERSION,
        BYTE_SELECT_MAX_PACKET_SIZE,
    )
}

#[test]
fn well_behaving_server_packets_no_control_data_test() {
    let mut receiver = server();
    let p0 = standard_request();
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::Waiting);

    let mut p1 = vec![b'a'; usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE)];
    // 0--- ---- data packet, -001 ---- counter 1, ---- 1--- first,
    // ---- -0-- not last.
    p1[0] = 0x18;
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ReceivingData);

    // -010 ---- counter 2, ---- 0--- not first, ---- -1-- last.
    let p2 = vec![0x24, b'c', b'd'];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(
        receiver.get_data_message(),
        b"aaaaaaaaaaaaaaaaaaacd".to_vec()
    );

    // -011 ---- counter 3, ---- 1--- first, ---- -1-- last.
    let p3 = vec![0x3C, b'g', b'o', b'o', b'g', b'l', b'e'];
    receiver.receive_packet(&p3);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"google".to_vec());

    // Control packet, -100 ---- counter 4, command 2 (close), reason 0x80.
    let p4 = vec![0xC2, EMPTY_UPPER_BYTE, 0x80];
    receiver.receive_packet(&p4);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::ApplicationError
    );
}

#[test]
fn well_behaving_server_packets_with_full_control_data_test() {
    let mut receiver = server();
    let mut p0 = standard_request();
    p0.extend_from_slice(b"abcdefghijklm");
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"abcdefghijklm".to_vec());

    let mut p1 = vec![b'o'; usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE)];
    p1[0] = 0x18;
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ReceivingData);

    let p2 = vec![0x24, b'p', b'q'];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(
        receiver.get_data_message(),
        b"ooooooooooooooooooopq".to_vec()
    );

    // -011 ---- counter 3, command 2 (close), reason 0 (close without error).
    let p3 = vec![0xB2, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR];
    receiver.receive_packet(&p3);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::CloseWithoutError
    );
}

#[test]
fn well_behaving_server_packets_with_some_control_data_test() {
    let mut receiver = server();
    let mut p0 = standard_request();
    p0.push(b'a');
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"a".to_vec());

    let mut p1 = vec![b'o'; usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE)];
    p1[0] = 0x18;
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ReceivingData);

    let p2 = vec![0x24, b'p', b'q'];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(
        receiver.get_data_message(),
        b"ooooooooooooooooooopq".to_vec()
    );

    let p3 = vec![0xB2, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR];
    receiver.receive_packet(&p3);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::CloseWithoutError
    );
}

#[test]
fn well_behaving_client_packets_no_control_data_test() {
    let mut receiver = client();
    let selected_packet_size: u8 = 30;
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        selected_packet_size,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::Waiting);
    assert_eq!(
        receiver.get_max_packet_size(),
        u16::from(selected_packet_size)
    );

    let mut p1 = vec![b'o'; usize::from(selected_packet_size)];
    // 0--- ---- data, -001 ---- counter 1, ---- 1--- first, ---- -1-- last.
    p1[0] = 0x1C;
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(
        receiver.get_data_message(),
        vec![b'o'; usize::from(selected_packet_size) - 1]
    );

    const APPLICATION_ERROR: u8 = 0x80;
    // -010 ---- counter 2, command 2 (close).
    let p2 = vec![0xA2, EMPTY_UPPER_BYTE, APPLICATION_ERROR];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::ApplicationError
    );
}

#[test]
fn well_behaving_client_packets_with_full_control_data_test() {
    let mut receiver = client();
    let mut p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    p0.extend_from_slice(b"abcdefghijklmno");
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"abcdefghijklmno".to_vec());

    // -001 ---- counter 1, ---- 1--- first, ---- -1-- last.
    let p1 = vec![0x1C, b'g', b'o', b'o', b'g', b'l', b'e'];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"google".to_vec());

    let p2 = vec![0xA2, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::CloseWithoutError
    );
}

#[test]
fn well_behaving_client_packets_with_some_control_data_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
        b'a',
        b'b',
        b'c',
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"abc".to_vec());

    let p1 = vec![0x1C, b'g', b'o', b'o', b'g', b'l', b'e'];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), b"google".to_vec());

    let p2 = vec![0xA2, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::CloseWithoutError
    );
}

#[test]
fn legacy_close_without_reason_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, command 2 (close), with no reason: an unknown error.
    let p1 = vec![0x92];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::UnknownError
    );
}

#[test]
fn one_byte_packet_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, ---- 1--- first, ---- -1-- last. Only the header.
    let p1 = vec![0x1C];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::DataReady);
    assert_eq!(receiver.get_data_message(), Vec::<u8>::new());
}

#[test]
fn empty_packet_test() {
    let mut receiver = client();
    let p0: Vec<u8> = Vec::new();
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(receiver.get_receiver_error(), ReceiverError::EmptyPacket);
}

#[test]
fn server_receiving_connection_response_test() {
    let mut receiver = server();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::ClientReceivedConnectionRequest
    );
}

#[test]
fn client_receiving_connection_request_test() {
    let mut receiver = client();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::ServerReceivedConnectionResponse
    );
}

#[test]
fn receive_connection_close_in_connecting() {
    let mut receiver = server();
    let p0 = vec![0x82, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::ReceivedConnectionCloseInConnecting
    );
}

#[test]
fn receive_data_in_connecting() {
    let mut receiver = server();
    let p3 = vec![0x08, b'a', b'b', b'c', b'd'];
    receiver.receive_packet(&p3);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::ReceivedDataInConnecting
    );
}

#[test]
fn connection_request_too_small_test() {
    let mut receiver = server();
    let p0 = vec![
        CONTROL_REQUEST_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidConnectionRequestSize
    );
}

#[test]
fn connection_request_too_large_test() {
    let mut receiver = server();
    let mut p0 = vec![0u8; usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE) + 1];
    p0[0] = CONTROL_REQUEST_HEADER;
    p0[2] = BYTE_WEAVE_VERSION;
    p0[4] = BYTE_WEAVE_VERSION;
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidConnectionRequestSize
    );
}

#[test]
fn connection_response_too_small_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidConnectionResponseSize
    );
}

#[test]
fn connection_response_too_large_test() {
    let mut receiver = client();
    let mut p0 = vec![0u8; usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE) + 1];
    p0[0] = CONTROL_RESPONSE_HEADER;
    p0[2] = BYTE_WEAVE_VERSION;
    p0[4] = BYTE_DEFAULT_MAX_PACKET_SIZE;
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidConnectionResponseSize
    );
}

#[test]
fn connection_close_too_large_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // Command 2 (close) with one byte too many.
    let p1 = vec![0x92, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR, b'a'];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidConnectionCloseSize
    );
}

#[test]
fn data_packet_too_large_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    let mut p1 = vec![b'a'; usize::from(BYTE_DEFAULT_MAX_PACKET_SIZE) + 1];
    p1[0] = 0x1C;
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidDataPacketSize
    );
}

#[test]
fn first_packet_no_first_nor_last_bit_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, neither first nor last.
    let p1 = vec![0x10];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_reason_to_close(),
        ReasonForClose::ReceivedPacketOutOfSequence
    );
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::IncorrectDataFirstBit
    );
}

#[test]
fn first_packet_no_first_yes_last_bit_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, last but not first.
    let p1 = vec![0x14];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_reason_to_close(),
        ReasonForClose::ReceivedPacketOutOfSequence
    );
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::IncorrectDataFirstBit
    );
}

#[test]
fn non_first_packet_yes_first_bit_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, first, not last.
    let p1 = vec![0x18];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ReceivingData);

    // -010 ---- counter 2, first again: out of sequence.
    let p2 = vec![0x28];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_reason_to_close(),
        ReasonForClose::ReceivedPacketOutOfSequence
    );
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::IncorrectDataFirstBit
    );
}

#[test]
fn out_of_order_packet_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // -010 ---- counter 2, but 1 was expected.
    let p1 = vec![0x20];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_reason_to_close(),
        ReasonForClose::ReceivedPacketOutOfSequence
    );
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::PacketOutOfSequence
    );
}

#[test]
fn invalid_version_in_connection_request_test() {
    let mut receiver = server();
    let wrong_version: u8 = 2;
    let p0 = request(
        wrong_version,
        BYTE_WEAVE_VERSION,
        BYTE_SELECT_MAX_PACKET_SIZE,
    );
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_reason_to_close(),
        ReasonForClose::NoCommonVersionSupported
    );
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::NotSupportedRequestedVersion
    );
}

#[test]
fn invalid_max_packet_size_in_connection_request_test() {
    let mut receiver = server();
    let small_max_packet_size: u8 = 19;
    let p0 = request(
        BYTE_WEAVE_VERSION,
        BYTE_WEAVE_VERSION,
        small_max_packet_size,
    );
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidRequestedMaxPacketSize
    );
}

#[test]
fn invalid_selected_version_in_connection_response_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(
        receiver.get_reason_to_close(),
        ReasonForClose::NoCommonVersionSupported
    );
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::NotSupportedSelectedVersion
    );
}

#[test]
fn invalid_selected_max_packet_size_in_connection_response_test() {
    let mut receiver = client();
    let small_max_packet_size: u8 = 19;
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        small_max_packet_size,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidSelectedMaxPacketSize
    );
}

#[test]
fn unrecognized_reason_for_close_in_connection_close_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::Waiting);

    let invalid_reason_for_close: u8 = 5;
    let p1 = vec![0x92, EMPTY_UPPER_BYTE, invalid_reason_for_close];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::UnrecognizedReasonForClose
    );
}

#[test]
fn unrecognized_control_command_bit_two_test() {
    let mut receiver = server();
    // Command 4, which has bit two set.
    let mut p0 = standard_request();
    p0[0] = 0x84;
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::UnrecognizedControlCommand
    );
}

#[test]
fn invalid_control_command_bit_three_test() {
    let mut receiver = client();
    // Command 8, which has bit three set.
    let p0 = vec![
        0x88,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::UnrecognizedControlCommand
    );
}

#[test]
fn invalid_bit_one_in_data_packet_header_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, first and last, with bit one set.
    let p1 = vec![0x1E, b'a'];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::DataHeaderLowBitsNotCleared
    );
}

#[test]
fn invalid_bit_zero_in_data_packet_header_test() {
    let mut receiver = client();
    let p0 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_DEFAULT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, first and last, with bit zero set.
    let p1 = vec![0x1D, b'a'];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::DataHeaderLowBitsNotCleared
    );
}

#[test]
fn received_packet_in_error_state() {
    let mut receiver = client();
    let p0: Vec<u8> = Vec::new();
    receiver.receive_packet(&p0);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);

    // A valid connection response after the error changes nothing.
    let p1 = vec![
        CONTROL_RESPONSE_HEADER,
        EMPTY_UPPER_BYTE,
        BYTE_WEAVE_VERSION,
        EMPTY_UPPER_BYTE,
        BYTE_SELECT_MAX_PACKET_SIZE,
    ];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(receiver.get_receiver_error(), ReceiverError::EmptyPacket);
}

#[test]
fn received_packet_in_connection_closed_state_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    let p1 = vec![0x92, EMPTY_UPPER_BYTE, CLOSE_WITHOUT_ERROR];
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ConnectionClosed);
    assert_eq!(
        receiver.get_reason_for_close(),
        ReasonForClose::CloseWithoutError
    );

    // -010 ---- counter 2, data, in the closed state.
    let p2 = vec![0x2C, b'a'];
    receiver.receive_packet(&p2);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::ReceivedPacketInConnectionClosed
    );
}

#[test]
fn multiple_control_packet_test() {
    let mut receiver = server();
    receiver.receive_packet(&standard_request());
    assert_eq!(receiver.get_state(), State::Waiting);

    // -001 ---- counter 1, command 0 (request) again, during a transaction.
    let mut p1 = standard_request();
    p1[0] = 0x90;
    receiver.receive_packet(&p1);
    assert_eq!(receiver.get_state(), State::ErrorDetected);
    assert_eq!(receiver.get_reason_to_close(), ReasonForClose::UnknownError);
    assert_eq!(
        receiver.get_receiver_error(),
        ReceiverError::InvalidControlCommandInDataTransaction
    );
}
