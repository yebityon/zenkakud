use std::io::{self, BufRead, Read, Write};
use serde_json::{json, Value};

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

pub fn write_payload_as_json(output: &mut impl Write, message: Value) -> io::Result<()> {
    let payload: Vec<u8> = serde_json::to_vec(&message)?;
    write!(output, "Content-Length: {}\r\n\r\n", payload.len())?;
    output.write_all(&payload)?;
    output.flush()
}

pub fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// 文書の先頭から順に並んだ全角スペースの位置を、LSPの `result.data` 形式に変換する。
/// 入力は0始まりの行番号とUTF-16の列番号。
pub fn encode_semantic_tokens(positions: &[(u32, u32)]) -> Vec<u32> {
    let mut data = Vec::with_capacity(positions.len() * 5);
    let (mut previous_line, mut previous_column) = (0, 0);
    for &(line, column) in positions {
        let delta_line = line - previous_line;
        let delta_column = if delta_line == 0 {
            column - previous_column
        } else {
            column
        };

        // 1トークンは [行差分, 開始列の差分, 長さ, 型番号, 修飾子] の5値。
        // 全角スペースはUTF-16で長さ1、型はlegendの0番目 (zenkakuSpace)、修飾子は0（なし）。
        data.extend_from_slice(&[delta_line, delta_column, 1, 0, 0]);
        (previous_line, previous_column) = (line, column);
    }
    data
}


#[cfg(test)]
mod lsp_response_tests;

#[cfg(test)]
mod read_lsp_payload_tests;
