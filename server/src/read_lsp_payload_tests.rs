use super::read_lsp_payload;
use std::io::ErrorKind;

#[test]
fn reads_utf8_payload_by_byte_length() {
    let payload = "{\"text\":\"A\u{3000}B\"}";
    let frame = format!("Content-Length: {}\r\n\r\n{payload}", payload.len());
    let mut input = frame.as_bytes();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap().as_deref(),
        Some(payload.as_bytes())
    );
}

#[test]
fn returns_payload_bytes_without_decoding_json() {
    let mut input = b"Content-Length: 2\r\n\r\n\xff\x00".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap().as_deref(),
        Some(&b"\xff\x00"[..])
    );
}

#[test]
fn reads_content_length_case_insensitively_and_skips_other_headers() {
    let mut input = b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n\
        content-length: 2\r\nX-Extra: value\r\n\r\n{}"
        .as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap().as_deref(),
        Some(&b"{}"[..])
    );
}

#[test]
fn reads_consecutive_messages_without_consuming_the_next_header() {
    let mut input = b"Content-Length: 2\r\n\r\n{}Content-Length: 4\r\n\r\nnull".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap().as_deref(),
        Some(&b"{}"[..])
    );
    assert_eq!(
        read_lsp_payload(&mut input).unwrap().as_deref(),
        Some(&b"null"[..])
    );
    assert_eq!(read_lsp_payload(&mut input).unwrap(), None);
}

#[test]
fn returns_none_for_empty_input() {
    let mut input: &[u8] = b"";

    assert_eq!(read_lsp_payload(&mut input).unwrap(), None);
}

#[test]
fn rejects_headers_without_content_length() {
    let mut input = b"Content-Type: application/vscode-jsonrpc\r\n\r\n{}".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn rejects_a_header_missing_its_colon() {
    let mut input = b"Content-Length 2\r\n\r\n{}".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn rejects_non_numeric_content_length() {
    let mut input = b"Content-Length: nope\r\n\r\n{}".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}

#[test]
fn reports_eof_before_the_header_terminator() {
    let mut input = b"Content-Length: 2\r\n".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}

#[test]
fn reports_eof_when_the_payload_is_shorter_than_declared() {
    let mut input = b"Content-Length: 3\r\n\r\n{}".as_slice();

    assert_eq!(
        read_lsp_payload(&mut input).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}
