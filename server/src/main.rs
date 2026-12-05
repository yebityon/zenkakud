use serde_json::{json, value, Value};
use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use zenkakud_lsp::{
    encode_semantic_tokens, find_full_width_spaces, read_lsp_payload, rpc_error,
    write_payload_as_json,
};

#[derive(PartialEq, Eq)]
enum State {
    Starting,
    Running,
    Shutdown,
}

#[derive(Debug, PartialEq)]
struct Request {
    id: Value,
    method: String,
    params: Value,
}

#[derive(Debug, PartialEq)]
struct Notification {
    method: String,
    params: Value,
}

/// 受け取ったJSON-RPC 2.0のメッセージの種類
/// Request: 応答が必要な呼び出し。`id`（数値か文字列）と `method` を持つ。
/// Notification: 応答しない通知。`method` を持ち、`id` を持たない。
/// Resopnse:  こちらが送ったrequestへの応答。`id`（数値・文字列・`null`）と、`result` か `error` を持つ。
/// どれにも当てはまらないもの。`-32600` の応答に使うため、読み取れた `id` を持つ（読み取れなければ `null`）。
#[derive(Debug, PartialEq)]
enum Message {
    Request(Request),
    Notification(Notification),
    Response { id: Value },
    Invalid { id: Value },
}

fn is_request_id(id: &Value) -> bool {
    id.is_number() || id.is_string()
}

fn is_response_id(id: &Value) -> bool {
    is_request_id(id) || id.is_null()
}

fn has_result_or_error(message: &Value) -> bool {
    message.get("result").is_some() || message.get("error").is_some()
}

impl From<Value> for Message {
    fn from(mut message: Value) -> Self {
        let id = message.get("id").cloned();
        let method: Option<String> = message
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let params: Value = message
            .get_mut("params")
            .map(Value::take)
            .unwrap_or(Value::Null);
        match (id, method, params) {
            (Some(id), Some(method), params) if is_request_id(&id) => {
                Message::Request(Request { id, method, params })
            }
            (None | Some(Value::Null), Some(method), params) => {
                Message::Notification(Notification { method, params })
            }
            (Some(id), _, _) if is_response_id(&id) && has_result_or_error(&message) => {
                Message::Response { id }
            }
            (id, _, _) => Message::Invalid {
                id: id.filter(is_request_id).unwrap_or(Value::Null),
            },
        }
    }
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
    // key is DocumentUri, value is the semantic tokens data (`result.data`) of Zenkaku spaces
    let mut tokens_by_uri: HashMap<String, Vec<u32>> = HashMap::new();

    while let Some(payload) = read_lsp_payload(input)? {
        let Ok(message) = serde_json::from_slice::<Value>(&payload) else {
            write_payload_as_json(output, rpc_error(&Value::Null, -32700, "Parse error"))?;
            continue;
        };
        let message: Message = Message::from(message);
        match message {
            Message::Request(request) => {
                let document_uri = request.params["textDocument"]["uri"].as_str();
                let character_indexes: Option<&[u32]> = if let Some(uri) = document_uri {
                    Some(tokens_by_uri.get(uri).map(Vec::as_slice).unwrap_or(&[]))
                } else {
                    None
                };
                let reply = match handle_request(&request, &state, character_indexes) {
                    RequestOutcome::Transition { next_state, reply } => {
                        state = next_state;
                        reply
                    }
                    RequestOutcome::Reply(reply) => reply,
                };
                write_payload_as_json(output, reply)?;
            }
            Message::Notification(notification) => {
                let uri = notification.params["textDocument"]["uri"].as_str();
                match (notification.method.as_str(), uri, &notification.params) {
                    ("exit", _, _) => return Ok(state == State::Shutdown),
                    (_, Some(uri), _) if state == State::Running => {
                        if let Some(params) =
                            handle_document_notification(&notification, uri, &mut tokens_by_uri)
                        {
                            write_payload_as_json(
                                output,
                                json!({
                                    "jsonrpc": "2.0",
                                    "method": "textDocument/publishDiagnostics",
                                    "params": params
                                }),
                            )?;
                        }
                    }
                    (_, _, _) => {
                        continue;
                    }
                };
            }
            Message::Response { .. } => {
                continue; /* since zenkakud does not use response */
            }
            Message::Invalid { id } => {
                write_payload_as_json(output, rpc_error(&id, -32600, "Invalid Request"))?
            }
        }
    }
    Ok(true)
}

// TODO: hanlde requestとrequestのvalidationはわける
fn handle_request(req: &Request, state: &State, current_data: Option<&[u32]>) -> RequestOutcome {
    match (state, req.method.as_str()) {
        (State::Starting, "initialize") => RequestOutcome::Transition {
            next_state: State::Running,
            reply: json!({
                "jsonrpc": "2.0",
                "id": req.id,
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
            reply: json!({"jsonrpc": "2.0", "id": req.id, "result": null}),
        },
        (State::Running, "textDocument/semanticTokens/full") => {
            if let Some(data) = current_data {
                RequestOutcome::Reply(
                    json!({"jsonrpc": "2.0", "id": req.id, "result": {"data": data}}),
                )
            } else {
                RequestOutcome::Reply(rpc_error(&req.id, -32602, "Invalid params"))
            }
        }
        (State::Starting, _) => {
            RequestOutcome::Reply(rpc_error(&req.id, -32002, "Server not initialized"))
        }
        (State::Shutdown, _) | (_, "initialize") => {
            RequestOutcome::Reply(rpc_error(&req.id, -32600, "Invalid Request"))
        }
        _ => RequestOutcome::Reply(rpc_error(&req.id, -32601, "Method not found")),
    }
}

fn handle_document_notification(
    notification: &Notification,
    uri: &str,
    tokens_by_uri: &mut HashMap<String, Vec<u32>>,
) -> Option<Value> {
    let params = &notification.params;
    let document = &params["textDocument"];
    let text = match notification.method.as_str() {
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
mod session_tests;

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
