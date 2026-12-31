use loom_asset_values::{Limits, answer, json};

fn frame(operation: u32, body: &[u8]) -> Vec<u8> {
    let mut message = (body.len() as u32).to_be_bytes().to_vec();
    message.extend(*b"LAS1\0\x01\x01\0");
    message.extend(operation.to_be_bytes());
    message.extend(0x0102_0304_0506_0708_u64.to_be_bytes());
    message.extend(0x1112_1314_1516_1718_u64.to_be_bytes());
    message.extend([0; 4]);
    message.extend(body);
    message
}

fn replied(request: &[u8], status: u8, body: &[u8]) -> Vec<u8> {
    let mut reply = (body.len() as u32).to_be_bytes().to_vec();
    reply.extend(&request[4..10]);
    reply.extend([2, status]);
    reply.extend(&request[12..36]);
    reply.extend(body);
    reply
}

#[test]
fn a_reply_repeats_the_operation_and_both_numbers_of_its_request() {
    let request = frame(3, b"[1]");
    let payload = json(b"[1]", Limits::JSON, false, false).unwrap();
    assert_eq!(answer(&request).unwrap(), replied(&request, 0, &payload));
}

#[test]
fn a_body_that_cannot_be_read_gets_an_empty_reply_of_failure() {
    for operation in [1, 3, 4, 5, 6, 7, 9] {
        let request = frame(operation, b"{");
        assert_eq!(answer(&request).unwrap(), replied(&request, 1, &[]), "{operation}");
    }
}

#[test]
fn every_operation_reads_its_body_by_its_own_rules() {
    for (operation, body, is_read) in [
        (3, b"[1]".as_slice(), true),
        (4, b"[1]", false),
        (9, b"[1]", false),
        (4, b"{}", true),
        (9, b"{}", true),
        (3, br#"{"a":1,"a":2}"#, true),
        (7, br#"{"a":1,"a":2}"#, false),
        (5, &[6, 1, 5, 2, b'i', b'd'], true),
        (6, &[6, 1, 5, 2, b'i', b'd'], false),
        (6, &[b'L', b'S', b'T', b'1', 1, 1, b'a', 2], true),
    ] {
        assert_eq!(answer(&frame(operation, body)).unwrap()[11], u8::from(!is_read), "{operation} {body:?}");
    }
}

#[test]
fn an_operation_that_is_not_answered_here_is_refused() {
    for operation in [0, 2, 8, 10, 0x0100_0003, u32::MAX] {
        assert_eq!(answer(&frame(operation, b"[]")), None, "{operation}");
    }
}

#[test]
fn a_frame_is_exactly_as_long_as_it_says() {
    let request = frame(3, b"[]");
    for length in 0..request.len() {
        assert_eq!(answer(&request[..length]), None, "{length}");
    }
    assert_eq!(answer(&[request.as_slice(), &[0]].concat()), None);
    for said in [0, 1, 3, u32::MAX] {
        let mut wrong = request.clone();
        wrong[..4].copy_from_slice(&said.to_be_bytes());
        assert_eq!(answer(&wrong), None, "{said}");
    }
}

#[test]
fn magic_version_kind_status_and_reserved_bytes_have_one_value_each() {
    let request = frame(3, b"[]");
    for place in (4..12).chain(32..36) {
        for byte in (0..=255).filter(|&byte| byte != request[place]) {
            let mut wrong = request.clone();
            wrong[place] = byte;
            assert_eq!(answer(&wrong), None, "{place} {byte}");
        }
    }
}

#[test]
fn neither_number_of_a_request_is_zero() {
    for start in [16, 24] {
        let mut request = frame(3, b"[]");
        request[start..start + 8].fill(0);
        assert_eq!(answer(&request), None, "{start}");
        request[start + 7] = 1;
        assert!(answer(&request).is_some(), "{start}");
    }
}

#[test]
fn a_request_body_ends_at_the_limit_of_its_operation() {
    for (operation, most) in [
        (1, 16 << 20),
        (3, 64 << 10),
        (4, 16 << 10),
        (5, 4 << 20),
        (6, (4 << 20) + (64 << 10)),
        (7, 2 << 20),
        (9, 1 << 20),
    ] {
        assert_eq!(answer(&frame(operation, b"")), None, "{operation}");
        assert!(answer(&frame(operation, &vec![b' '; most])).is_some(), "{operation}");
        assert_eq!(answer(&frame(operation, &vec![b' '; most + 1])), None, "{operation}");
    }
}
