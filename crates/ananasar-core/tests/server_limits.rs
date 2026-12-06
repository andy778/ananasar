//! The server's request limits and exception replies at their boundaries.
#![allow(clippy::panic, reason = "test code: a panic is a failed test")]

use ananasar_core::protocol::{Exception, build};
use ananasar_core::registers::{Bank, RegisterFile};
use ananasar_core::server::{MAX_READ, Outcome, ServerConfig, process};

/// Process one request with the default configuration.
fn run(regs: &mut RegisterFile, function: u8, pdu: &[u8]) -> Outcome {
    process(&ServerConfig::default(), regs, &build(1, 1, function, pdu))
}

fn exception(function: u8, e: Exception) -> Outcome {
    Outcome::Reply(build(1, 1, function | 0x80, &[e as u8]))
}

/// An FC16 PDU writing at address 0, with `data_len` bytes of 0x11.
fn write_multiple(count: u16, data_len: u8) -> Vec<u8> {
    let mut pdu = [[0, 0], count.to_be_bytes()].concat();
    pdu.push(data_len);
    pdu.resize(pdu.len().saturating_add(usize::from(data_len)), 0x11);
    pdu
}

/// An FC23 PDU reading and writing at address 0, with `data_len` bytes of 0x11.
fn read_write(read_count: u16, write_count: u16, data_len: u8) -> Vec<u8> {
    let mut pdu = [[0, 0], read_count.to_be_bytes()].concat();
    pdu.extend(write_multiple(write_count, data_len));
    pdu
}

/// The request is refused as an illegal data value and writes nothing.
fn assert_illegal_value(function: u8, pdu: &[u8]) {
    let mut regs = RegisterFile::new();
    assert_eq!(run(&mut regs, function, pdu), exception(function, Exception::IllegalDataValue), "{pdu:02x?}");
    assert_eq!(regs.get(Bank::Holding, 0), 0, "a refused request wrote: {pdu:02x?}");
}

#[test]
fn write_multiple_refuses_quantities_outside_its_limits() {
    assert_illegal_value(0x10, &write_multiple(0, 0));
    // The largest over-limit request whose length still fits in one byte.
    assert_illegal_value(0x10, &write_multiple(124, 248));
}

#[test]
fn read_write_multiple_refuses_a_read_quantity_outside_its_limits() {
    assert_illegal_value(0x17, &read_write(0, 1, 2));
    assert_illegal_value(0x17, &read_write(MAX_READ.saturating_add(1), 1, 2));
}

#[test]
fn read_write_multiple_refuses_a_write_quantity_outside_its_limits() {
    assert_illegal_value(0x17, &read_write(1, 0, 0));
    assert_illegal_value(0x17, &read_write(1, 122, 244));
}

#[test]
fn read_write_multiple_refuses_a_byte_count_that_disagrees_with_the_quantity() {
    assert_illegal_value(0x17, &read_write(1, 2, 2));
    assert_illegal_value(0x17, &read_write(1, 1, 4));
}

#[test]
fn read_write_multiple_accepts_both_quantities_at_their_limits() {
    let mut regs = RegisterFile::new();
    let Outcome::Reply(reply) = run(&mut regs, 0x17, &read_write(MAX_READ, 121, 242)) else {
        panic!("no reply");
    };
    // Function byte, then the read's byte count.
    assert_eq!(reply.get(7..9), Some([0x17, 250].as_slice()));
    assert_eq!(regs.get(Bank::Holding, 120), 0x1111);
    assert_eq!(regs.get(Bank::Holding, 121), 0);
}

#[test]
fn a_bad_header_with_the_exception_bit_already_set_keeps_it_in_the_reply() {
    let mut request = build(1, 1, 0x83, &[0, 0, 0, 1]);
    if let Some(protocol_id) = request.get_mut(3) {
        *protocol_id = 1;
    }
    let mut expected = build(1, 1, 0x83, &[Exception::IllegalFunction as u8]);
    if let Some(protocol_id) = expected.get_mut(3) {
        *protocol_id = 1;
    }
    let outcome = process(&ServerConfig::default(), &mut RegisterFile::new(), &request);
    assert_eq!(outcome, Outcome::ReplyAndClose(expected));
}
