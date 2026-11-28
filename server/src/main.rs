use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use zenkakud_lsp::read_lsp_payload;
use zenkakud_lsp::rpc_error;
use zenkakud_lsp::write_palyad_as_json;

//
// Zed <-> wasm <-> ZenkakuDLsp
//

#[derive(PartialEq, Eq)]
enum State {
    Starting,
    Running,
    Shutdown,
}

enum RequestOutcome {
    Transition { next_state: State, reply: Value },
    Reply(Value),
}

fn main() -> ExitCode {
    match run_lsp_session(&mut io::stdin().lock(), &mut io::stdout().lock()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("zenkakud-lsp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_lsp_session(input: &mut impl BufRead, output: &mut impl Write) -> io::Result<bool> {
    let mut state = State::Starting;
    // index of Zenkaku space,key is DocumentUri, value is the position of Zenkaku Space 
    let mut tokens_by_uri: HashMap<String, Vec<u32>> = HashMap::new();

    while let Some(payload) = read_lsp_payload(input)? {
        let Ok(message) = serde_json::from_slice::<Value>(&payload) else {
            write_palyad_as_json(output, rpc_error(&Value::Null, -32700, "Parse error"))?;
            continue;
        };
        let id = message.get("id");
        let Some(method) = message["method"].as_str() else {
            write_palyad_as_json(
                output,
                rpc_error(id.unwrap_or(&Value::Null), -32600, "Invalid request"),
            )?;
            continue;
        };
        let params = &message["params"];
        let document_uri = params["textDocument"]["uri"].as_str();
        let character_indexes: Option<&[u32]> = if let Some(uri) = document_uri {
            Some(tokens_by_uri.get(uri).map(Vec::as_slice).unwrap_or(&[]))
        } else {
            None
        };

        if method == "exit" && id.is_none() {
            return Ok(state == State::Shutdown);
        }

        if let Some(id) = id {
            let reply = match handle_request(id, method, &state, character_indexes) {
                RequestOutcome::Transition { next_state, reply } => {
                    state = next_state;
                    reply
                }
                RequestOutcome::Reply(reply) => reply,
            };
            write_palyad_as_json(output, reply)?;
        } else if let (State::Running, Some(uri)) = (&state, document_uri) {
            if let Some(params) =
                handle_document_notification(method, params, uri, &mut tokens_by_uri)
            {
                write_palyad_as_json(
                    output,
                    json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/publishDiagnostics",
                        "params": params
                    }),
                )?;
            }
        }
    }
    Ok(true)
}

// TODO: hanlde requestとrequestのvalidationはわける
fn handle_request(
    id: &Value,
    method: &str,
    state: &State,
    current_data: Option<&[u32]>,
) -> RequestOutcome {
    match (state, method) {
        (State::Starting, "initialize") => RequestOutcome::Transition {
            next_state: State::Running,
            reply: json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "capabilities": {
                        "positionEncoding": "utf-16",
                        "textDocumentSync": {"openClose": true, "change": 1},
                        "semanticTokensProvider": {
                            "legend": {"tokenTypes": ["zenkakuSpace"], "tokenModifiers": []},
                            "full": true
                        }
                    },
                    "serverInfo": {
                        "name": "zenkakud-lsp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
        },
        (State::Running, "shutdown") => RequestOutcome::Transition {
            next_state: State::Shutdown,
            reply: json!({"jsonrpc": "2.0", "id": id, "result": null}),
        },
        (State::Running, "textDocument/semanticTokens/full") => {
            if let Some(data) = current_data {
                RequestOutcome::Reply(json!({"jsonrpc": "2.0", "id": id, "result": {"data": data}}))
            } else {
                RequestOutcome::Reply(rpc_error(id, -32602, "Invalid Request"))
            }
        }
        (State::Starting, _) => {
            RequestOutcome::Reply(rpc_error(id, -32002, "Server not initialized"))
        }
        (State::Shutdown, _) | (_, "initialize") => {
            RequestOutcome::Reply(rpc_error(id, -32600, "Invalid request"))
        }
        _ => RequestOutcome::Reply(rpc_error(id, -32601, "Method not found")),
    }
}

fn handle_document_notification(
    method: &str,
    params: &Value,
    uri: &str,
    tokens_by_uri: &mut HashMap<String, Vec<u32>>,
) -> Option<Value> {
    let document = &params["textDocument"];
    let text = match method {
        "textDocument/didOpen" => document["text"].as_str()?,
        "textDocument/didChange" => {
            // didChangeのlastだけ文章の完全なspapshotをもつ
            let change = params["contentChanges"].as_array()?.last()?;
            if !change["range"].is_null() {
                return None;
            }
            change["text"].as_str()?
        }
        "textDocument/didClose" => {
            tokens_by_uri.remove(uri);
            return Some(json!({"uri": uri, "diagnostics": []}));
        }
        _ => return None,
    };
    let version = document["version"].as_i64()?;
    let positions = find_full_width_spaces(text);
    tokens_by_uri.insert(uri.to_owned(), encode_semantic_tokens(&positions));
    Some(json!({
        "uri": uri,
        "version": version,
        "diagnostics": diagnostics(&positions)
    }))
}

fn find_full_width_spaces(text: &str) -> Vec<(u32, u32)> {
    let mut positions = Vec::new();
    let mut line = 0;
    let mut column = 0;
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '\n' | '\r' => {
                if character == '\r' && characters.peek() == Some(&'\n') {
                    characters.next();
                }
                line += 1;
                column = 0;
            }
            '\u{3000}' => {
                positions.push((line, column));
                column += 1;
            }
            _ => column += character.len_utf16() as u32,
        }
    }
    positions
}

/// 文書の先頭から順に並んだ全角スペースの位置を、LSPの `result.data` 形式に変換する。
/// 入力は0始まりの行番号とUTF-16の列番号。
fn encode_semantic_tokens(positions: &[(u32, u32)]) -> Vec<u32> {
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

fn diagnostics(positions: &[(u32, u32)]) -> Vec<Value> {
    positions
        .iter()
        .map(|&(line, column)| {
            json!({
                "range": {
                    "start": {"line": line, "character": column},
                    "end": {"line": line, "character": column + 1}
                },
                "severity": 2,
                "source": "zenkakud-lsp",
                "code": "U+3000",
                "message": "Full-width space (U+3000)"
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_exact_utf16_ranges_across_supported_line_endings() {
        let positions =
            find_full_width_spaces("日🙂\u{3000}\u{3000}\r\n\t\u{3000}\n\u{3000}\r終\u{3000}");
        let warnings = diagnostics(&positions);
        let ranges: Vec<_> = warnings
            .iter()
            .map(|warning| warning["range"].clone())
            .collect();
        assert_eq!(
            json!(ranges),
            json!([
                {"start": {"line": 0, "character": 3}, "end": {"line": 0, "character": 4}},
                {"start": {"line": 0, "character": 4}, "end": {"line": 0, "character": 5}},
                {"start": {"line": 1, "character": 1}, "end": {"line": 1, "character": 2}},
                {"start": {"line": 2, "character": 0}, "end": {"line": 2, "character": 1}},
                {"start": {"line": 3, "character": 1}, "end": {"line": 3, "character": 2}}
            ])
        );
    }

    #[test]
    fn encodes_spaces_as_relative_utf16_tokens() {
        let positions = find_full_width_spaces("日🙂\u{3000}a\u{3000}\r\n\u{3000}");

        assert_eq!(
            encode_semantic_tokens(&positions),
            [
                0, 3, 1, 0, 0, // First token starts at UTF-16 column 3.
                0, 2, 1, 0, 0, // Same line, two units after the previous start.
                1, 0, 1, 0, 0, // New line, column 0.
            ]
        );
    }

    #[test]
    fn ignores_ascii_and_other_unicode_whitespace() {
        assert!(find_full_width_spaces("日本語 English\t\u{00a0}\u{2003}\u{200b}\n").is_empty());
    }
}
