use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use zenkakud_lsp::read_lsp_payload;
use zenkakud_lsp::write_palyad_as_json;
use zenkakud_lsp::rpc_error;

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
    // read_message convert Bufread to vector<u8>
    while let Some(payload)= read_lsp_payload(input)? {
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

        if method == "exit" && id.is_none() {
            return Ok(state == State::Shutdown);
        }

        if let Some(id) = id {
            let reply = match handle_request(id, method, &state) {
                RequestOutcome::Transition { next_state, reply } => {
                    state = next_state;
                    reply
                }
                RequestOutcome::Reply(reply) => reply,
            };
            write_palyad_as_json(output, reply)?;
        } else if state == State::Running {
            if let Some(params) = handle_document_notification(method, &message["params"]) {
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

fn handle_request(id: &Value, method: &str, state: &State) -> RequestOutcome {
    match (state, method) {
        (State::Starting, "initialize") => RequestOutcome::Transition {
            next_state: State::Running,
            reply: json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "capabilities": {
                        "positionEncoding": "utf-16",
                        "textDocumentSync": {"openClose": true, "change": 1}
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
        (State::Starting, _) => {
            RequestOutcome::Reply(rpc_error(id, -32002, "Server not initialized"))
        }
        (State::Shutdown, _) | (_, "initialize") => {
            RequestOutcome::Reply(rpc_error(id, -32600, "Invalid request"))
        }
        _ => RequestOutcome::Reply(rpc_error(id, -32601, "Method not found")),
    }
}

fn handle_document_notification(method: &str, params: &Value) -> Option<Value> {
    let document = &params["textDocument"];
    let uri = document["uri"].as_str()?;
    let text = match method {
        "textDocument/didOpen" => document["text"].as_str()?,
        "textDocument/didChange" => {
            // Full sync means the last change is a complete document snapshot.
            let change = params["contentChanges"].as_array()?.last()?;
            if !change["range"].is_null() {
                return None;
            }
            change["text"].as_str()?
        }
        "textDocument/didClose" => return Some(json!({"uri": uri, "diagnostics": []})),
        _ => return None,
    };
    Some(json!({
        "uri": uri,
        "version": document["version"].as_i64()?,
        "diagnostics": diagnostics(text)
    }))
}

fn diagnostics(text: &str) -> Vec<Value> {
    let mut diagnostics = Vec::new();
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
                diagnostics.push(json!({
                    "range": {
                        "start": {"line": line, "character": column},
                        "end": {"line": line, "character": column + 1}
                    },
                    "severity": 2,
                    "source": "zenkakud-lsp",
                    "code": "U+3000",
                    "message": "Full-width space (U+3000)"
                }));
                column += 1;
            }
            _ => column += character.len_utf16(),
        }
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_exact_utf16_ranges_across_supported_line_endings() {
        let warnings = diagnostics("日🙂\u{3000}\u{3000}\r\n\t\u{3000}\n\u{3000}\r終\u{3000}");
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
    fn ignores_ascii_and_other_unicode_whitespace() {
        assert!(diagnostics("日本語 English\t\u{00a0}\u{2003}\u{200b}\n").is_empty());
    }
}
