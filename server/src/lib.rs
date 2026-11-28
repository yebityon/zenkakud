use std::io::{self, BufRead, Read, Write};
use serde_json::{json, Value};

// #[derive(PartialEq, Eq)]
// enum State {
//     Starting,
//     Running,
//     Shutdown,
// }
//
// fn decode_document_from_lsp_to_json(
//     doc: &mut impl BufRead, output: &mut impl Write
// ) -> io::Result<bool> {
//     // todo: what is state?
//     let mut stat = State::Starging;
//
//     while let Some(payload) = read
// }




/** utility  */
// conver binary to vec<u8>
// Content-Length: 161\r\n\r\n<161バイトのUTF-8 JSON本文>
pub fn read_lsp_payload(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut buffer = String::new();
    if input.read_line(&mut buffer)? == 0 {
        return Ok(None);
    }

    let mut content_length: Option<u64> = None;
    const CONTENT_LENGTH: &str = "Content-Length";

    while buffer != "\r\n" && buffer != "\n" {
        let (key, value) = buffer
            .split_once(':')
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Invalid LSP header"))?;
        if key.eq_ignore_ascii_case(CONTENT_LENGTH) {
            content_length = Some(value.trim().parse::<u64>().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "Invalid LSP Content-Length")
            })?);
        }
        buffer.clear();

        // Read the next header line. EOF here means the headers are incomplete.
        if input.read_line(&mut buffer)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Incomplete LSP headers",
            ));
        }
    }
    let length = content_length
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Missing LSP Content-Length"))?;

    let mut payload = Vec::new();
    if input.take(length).read_to_end(&mut payload)? as u64 != length {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "LSP payload does not match to content-length",
        ));
    }
    Ok(Some(payload))
}

pub fn write_palyad_as_json(output: &mut impl Write, message: Value) -> io::Result<()> {
    let payload: Vec<u8> = serde_json::to_vec(&message)?;
    write!(output, "Content-Length: {}\r\n\r\n", payload.len())?;
    output.write_all(&payload)?;
    output.flush()
}

pub fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}


#[cfg(test)]
mod lsp_response_tests;

#[cfg(test)]
mod read_lsp_payload_tests;
