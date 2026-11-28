use super::{read_lsp_payload, rpc_error, write_payload_as_json};
use serde_json::{json, Value};
use std::io::{self, BufWriter, ErrorKind, Write};

#[test]
fn writes_and_flushes_a_frame_with_the_utf8_byte_length() {
    let mut output = BufWriter::with_capacity(128, Vec::new());

    write_payload_as_json(&mut output, json!({"text": "A\u{3000}B"})).unwrap();

    let expected = "Content-Length: 16\r\n\r\n{\"text\":\"A\u{3000}B\"}";
    assert_eq!(output.get_ref().as_slice(), expected.as_bytes());
}

#[test]
fn writes_consecutive_frames_that_the_reader_can_decode() {
    let messages = [
        json!({"jsonrpc": "2.0", "id": 7, "result": null}),
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {"diagnostics": []}
        }),
    ];
    let mut output = Vec::new();
    for message in &messages {
        write_payload_as_json(&mut output, message.clone()).unwrap();
    }

    let mut input = output.as_slice();
    for message in messages {
        let payload = read_lsp_payload(&mut input).unwrap().unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&payload).unwrap(), message);
    }
    assert_eq!(read_lsp_payload(&mut input).unwrap(), None);
}

#[test]
fn returns_an_io_error_when_the_payload_cannot_be_written() {
    let header = b"Content-Length: 4\r\n\r\n";
    let mut output = vec![0; header.len()];

    let error = write_payload_as_json(&mut output.as_mut_slice(), Value::Null).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::WriteZero);
    assert_eq!(output.as_slice(), header);
}

#[test]
fn propagates_a_flush_error() {
    struct FailingFlush;

    impl Write for FailingFlush {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(ErrorKind::BrokenPipe.into())
        }
    }

    let error = write_payload_as_json(&mut FailingFlush, Value::Null).unwrap_err();

    assert_eq!(error.kind(), ErrorKind::BrokenPipe);
}

#[test]
fn builds_json_rpc_errors_with_the_given_request_id() {
    for (id, code, message) in [
        (json!(7), -32600, "Invalid request"),
        (json!("request-1"), -32601, "Method not found"),
        (Value::Null, -32700, "Parse error"),
    ] {
        assert_eq!(
            rpc_error(&id, code, message),
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": code, "message": message}
            })
        );
    }
}
