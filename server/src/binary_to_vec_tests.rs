use super::binary_to_vec;
use std::io::ErrorKind;

#[test]
fn reads_utf8_payload_by_byte_length() {
    let payload = "{\"text\":\"A\u{3000}B\"}";
    let mut input = "Content-Length: 16\r\n\r\n{\"text\":\"A\u{3000}B\"}".as_bytes();

    let actual = binary_to_vec(&mut input).unwrap().unwrap();

    assert_eq!(actual, payload.as_bytes());
}

#[test]
fn consumes_all_headers_before_reading_the_payload() {
    let mut input = b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n\
        content-length: 2\r\nX-Extra: value\r\n\r\n{}"
        .as_slice();

    assert_eq!(
        binary_to_vec(&mut input).unwrap().as_deref(),
        Some(&b"{}"[..])
    );
}

#[test]
fn reads_consecutive_messages_without_consuming_the_next_header() {
    let mut input = b"Content-Length: 2\r\n\r\n{}Content-Length: 4\r\n\r\nnull".as_slice();

    assert_eq!(
        binary_to_vec(&mut input).unwrap().as_deref(),
        Some(&b"{}"[..])
    );
    assert_eq!(
        binary_to_vec(&mut input).unwrap().as_deref(),
        Some(&b"null"[..])
    );
    assert_eq!(binary_to_vec(&mut input).unwrap(), None);
}

#[test]
fn returns_none_for_empty_input() {
    let mut input: &[u8] = b"";

    assert_eq!(binary_to_vec(&mut input).unwrap(), None);
}

#[test]
fn rejects_headers_without_content_length() {
    let mut input = b"Content-Type: application/vscode-jsonrpc\r\n\r\n{}".as_slice();

    assert_eq!(
        binary_to_vec(&mut input).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn rejects_non_numeric_content_length() {
    let mut input = b"Content-Length: nope\r\n\r\n{}".as_slice();

    assert_eq!(
        binary_to_vec(&mut input).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn reports_eof_before_the_header_terminator() {
    let mut input = b"Content-Length: 2\r\n".as_slice();

    assert_eq!(
        binary_to_vec(&mut input).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}

#[test]
fn reports_eof_when_the_payload_is_shorter_than_declared() {
    let mut input = b"Content-Length: 3\r\n\r\n{}".as_slice();

    assert_eq!(
        binary_to_vec(&mut input).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}
