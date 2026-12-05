//! `run_lsp_session` をメモリ上の入出力で動かし、セッション全体の振る舞いを固定するテスト。
//! 仕様として満たさなければならない動作は、各テストのdocコメントに次の形で原文を書く。
//!
//! - `JSON RPC: 原文`: JSON-RPC 2.0 <https://www.jsonrpc.org/specification>
//! - `LSP: 原文`: LSP 3.17 <https://github.com/microsoft/language-server-protocol/tree/gh-pages/_specifications/lsp/3.17>
//!

use super::run_lsp_session;
use serde_json::{json, Value};
use zenkakud_lsp::{read_lsp_payload, write_payload_as_json};

const URI: &str = "file:///test.md";

struct Session {
    /// `run_lsp_session` の戻り値。`main` はこれを終了コードにする
    succeeded: bool,
    /// サーバーが出力したメッセージ（出力した順）
    replies: Vec<Value>,
}

fn run_session(messages: &[Value]) -> Session {
    let mut input = Vec::new();
    for message in messages {
        write_payload_as_json(&mut input, message.clone()).unwrap();
    }
    run_session_with_input(&input)
}

fn run_session_with_input(input: &[u8]) -> Session {
    let mut output = Vec::new();
    let succeeded = run_lsp_session(&mut &input[..], &mut output).unwrap();

    let mut replies = Vec::new();
    let mut rest = output.as_slice();
    while let Some(payload) = read_lsp_payload(&mut rest).unwrap() {
        replies.push(serde_json::from_slice(&payload).unwrap());
    }
    Session { succeeded, replies }
}

// クライアントが送るメッセージ

fn initialize(id: i64) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "initialize", "params": {"capabilities": {}}})
}

fn shutdown(id: i64) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "shutdown"})
}

fn exit() -> Value {
    json!({"jsonrpc": "2.0", "method": "exit"})
}

fn did_open(version: i64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": {
            "textDocument": {"uri": URI, "languageId": "markdown", "version": version, "text": text}
        }
    })
}

fn did_change(version: i64, text: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": {"uri": URI, "version": version},
            "contentChanges": [{"text": text}]
        }
    })
}

fn did_close() -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didClose",
        "params": {"textDocument": {"uri": URI}}
    })
}

fn semantic_tokens_full(id: i64, uri: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "textDocument/semanticTokens/full",
        "params": {"textDocument": {"uri": uri}}
    })
}

// サーバーが返すメッセージの期待値

fn initialize_reply(id: i64) -> Value {
    json!({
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
            "serverInfo": {"name": "zenkakud-lsp", "version": env!("CARGO_PKG_VERSION")}
        }
    })
}

fn error_reply(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn publish_diagnostics(version: i64, diagnostics: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {"uri": URI, "version": version, "diagnostics": diagnostics}
    })
}

/// `didClose` に対する診断の消去。`version` を含まない
fn clear_diagnostics() -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {"uri": URI, "diagnostics": []}
    })
}

fn full_width_space_diagnostic(line: u32, character: u32) -> Value {
    json!({
        "range": {
            "start": {"line": line, "character": character},
            "end": {"line": line, "character": character + 1}
        },
        "severity": 2,
        "source": "zenkakud-lsp",
        "code": "U+3000",
        "message": "Full-width space (U+3000)"
    })
}

// 初期化

/// initializeに、サーバーの機能を返す。
/// 応答の値は、このサーバーが宣言する機能で、仕様では決まっていない。
#[test]
fn initialize_returns_server_capabilities() {
    let session = run_session(&[initialize(1)]);

    assert_eq!(session.replies, [initialize_reply(1)]);
}

/// 初期化前のrequestに、未初期化のエラーを返す。
/// LSP: For a request the response should be an error with `code: -32002`. The message can be picked by the server.
#[test]
fn request_before_initialize_returns_server_not_initialized() {
    let session = run_session(&[semantic_tokens_full(1, URI)]);

    assert_eq!(
        session.replies,
        [error_reply(json!(1), -32002, "Server not initialized")]
    );
}

/// 初期化前のnotificationは捨てる。
/// LSP: Notifications should be dropped, except for the exit notification.
/// あとの `semanticTokens/full` が空を返すことは、仕様では決まっていない。
#[test]
fn notification_before_initialize_is_dropped() {
    let session = run_session(&[
        did_open(1, "A\u{3000}B"),
        initialize(1),
        semantic_tokens_full(2, URI),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            json!({"jsonrpc": "2.0", "id": 2, "result": {"data": []}}),
        ]
    );
}

/// 2回目のinitializeを受け付けない。
/// LSP: The `initialize` request may only be sent once.
/// 返すエラーコード `-32600` は、仕様では決まっていない。
#[test]
fn second_initialize_returns_invalid_request() {
    let session = run_session(&[initialize(1), initialize(2)]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(json!(2), -32600, "Invalid Request"),
        ]
    );
}

// 文書の同期と診断

/// didOpenで、全角スペースの診断を送る。
/// 何を検出し、どの位置・重大度・文で報告するかは、このサーバーの設計で、仕様では決まっていない。
/// `severity: 2` は警告（Warning）を表す。
#[test]
fn did_open_publishes_full_width_space_diagnostics() {
    let session = run_session(&[initialize(1), did_open(1, "A\u{3000}B")]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(1, json!([full_width_space_diagnostic(0, 1)])),
        ]
    );
}

/// didChangeで、最新の全文に対する診断を送る。
/// LSP: If only a text is provided it is considered to be the full content of the document.
/// LSP: When a file changes it is the server's responsibility to re-compute diagnostics and push them to the client. If the computed set is empty it has to push the empty array to clear former diagnostics.
#[test]
fn did_change_publishes_diagnostics_for_latest_text() {
    let session = run_session(&[
        initialize(1),
        did_open(1, "A\u{3000}B"),
        did_change(2, "AB"),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(1, json!([full_width_space_diagnostic(0, 1)])),
            publish_diagnostics(2, json!([])),
        ]
    );
}

/// didCloseで、診断を消す。
/// 閉じたときに診断を消すことは、仕様では必須ではない。LSPは、VS Codeのサーバーの規則として、閉じたときに消すやり方を紹介している。
/// `version` を含めないことも、仕様では決まっていない（省略できる項目）。
#[test]
fn did_close_clears_diagnostics() {
    let session = run_session(&[initialize(1), did_open(1, "A\u{3000}B"), did_close()]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(1, json!([full_width_space_diagnostic(0, 1)])),
            clear_diagnostics(),
        ]
    );
}

// Semantic Tokens

/// 開いている文書の全角スペースを、Semantic Tokensとして返す。
/// LSP: So each token is represented using 5 integers.
/// LSP: at index `5*i` - `deltaLine`: token line number, relative to the start of the previous token
/// LSP: at index `5*i+1` - `deltaStart`: token start character, relative to the start of the previous token (relative to 0 or the previous token's start if they are on the same line)
/// トークン型 `0`（legendの `zenkakuSpace`）と長さ `1` は、このサーバーの設計。
#[test]
fn semantic_tokens_full_returns_tokens_for_open_document() {
    let session = run_session(&[
        initialize(1),
        did_open(1, "A\u{3000}B\n\u{3000}"),
        semantic_tokens_full(2, URI),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(
                1,
                json!([
                    full_width_space_diagnostic(0, 1),
                    full_width_space_diagnostic(1, 0)
                ])
            ),
            json!({"jsonrpc": "2.0", "id": 2, "result": {"data": [0, 1, 1, 0, 0, 1, 0, 1, 0, 0]}}),
        ]
    );
}

/// Semantic Tokensに、最新の変更を反映する。
/// LSP: If only a text is provided it is considered to be the full content of the document.
#[test]
fn semantic_tokens_full_reflects_latest_change() {
    let session = run_session(&[
        initialize(1),
        did_open(1, "A\u{3000}B"),
        did_change(2, "\u{3000}AB"),
        semantic_tokens_full(2, URI),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(1, json!([full_width_space_diagnostic(0, 1)])),
            publish_diagnostics(2, json!([full_width_space_diagnostic(0, 0)])),
            json!({"jsonrpc": "2.0", "id": 2, "result": {"data": [0, 0, 1, 0, 0]}}),
        ]
    );
}

/// 閉じた文書のSemantic Tokensとして、空を返す。
/// 仕様では決まっていない。LSPは、要求に答えられるかどうかは、文書が開いているかどうかに左右されないとしている。
#[test]
fn semantic_tokens_full_after_did_close_returns_empty_data() {
    let session = run_session(&[
        initialize(1),
        did_open(1, "A\u{3000}B"),
        did_close(),
        semantic_tokens_full(2, URI),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(1, json!([full_width_space_diagnostic(0, 1)])),
            clear_diagnostics(),
            json!({"jsonrpc": "2.0", "id": 2, "result": {"data": []}}),
        ]
    );
}

/// 開いていない文書のSemantic Tokensとして、空を返す。
/// 仕様では決まっていない。
#[test]
fn semantic_tokens_full_for_unopened_document_returns_empty_data() {
    let session = run_session(&[
        initialize(1),
        semantic_tokens_full(2, "file:///unopened.md"),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            json!({"jsonrpc": "2.0", "id": 2, "result": {"data": []}}),
        ]
    );
}

/// `textDocument` のないSemantic Tokensのrequestに、引数が不正というエラーを返す。
/// JSON RPC: -32602 | Invalid params | Invalid method parameter(s).
#[test]
fn semantic_tokens_full_without_text_document_returns_invalid_params() {
    let session = run_session(&[
        initialize(1),
        json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/semanticTokens/full", "params": {}}),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(json!(2), -32602, "Invalid params"),
        ]
    );
}

// 対応していないメッセージ

/// 対応していないrequestに、メソッドがないというエラーを返す。
/// LSP: Every processed request must send a response back to the sender of the request.
/// JSON RPC: -32601 | Method not found | The method does not exist / is not available.
#[test]
fn unsupported_request_returns_method_not_found() {
    let session = run_session(&[
        initialize(1),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "textDocument/hover",
            "params": {"textDocument": {"uri": URI}, "position": {"line": 0, "character": 0}}
        }),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(json!(2), -32601, "Method not found"),
        ]
    );
}

/// `$/` で始まるrequestに、メソッドがないというエラーを返す。
/// LSP: If a server or client receives a request starting with '$/' it must error the request with error code `MethodNotFound` (e.g. `-32601`).
#[test]
fn dollar_request_returns_method_not_found() {
    let session = run_session(&[
        initialize(1),
        json!({"jsonrpc": "2.0", "id": 2, "method": "$/unknownRequest"}),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(json!(2), -32601, "Method not found"),
        ]
    );
}

/// 使わないnotificationには、何も返さない。
/// JSON RPC: The Server MUST NOT reply to a Notification, including those that are within a batch request.
/// LSP: A processed notification message must not send a response back.
/// LSP: If a server or client receives notifications starting with '$/' it is free to ignore the notification.
/// どの通知を処理するかは、このサーバーの設計。
#[test]
fn unsupported_notifications_are_ignored() {
    let session = run_session(&[
        initialize(1),
        json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        json!({"jsonrpc": "2.0", "method": "workspace/didChangeConfiguration", "params": {"settings": {}}}),
        json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": 1}}),
        json!({"jsonrpc": "2.0", "method": "$/setTrace", "params": {"value": "off"}}),
        json!({"jsonrpc": "2.0", "method": "textDocument/didSave", "params": {"textDocument": {"uri": URI}}}),
    ]);

    assert_eq!(session.replies, [initialize_reply(1)]);
}

/// `id` 付きの `exit` は、終了の合図として扱わない。
/// LSP: A notification to ask the server to exit its process.
/// JSON RPC: -32601 | Method not found | The method does not exist / is not available.
/// そのあとも処理を続けることは、仕様では決まっていない。
#[test]
fn exit_sent_as_request_returns_method_not_found() {
    let session = run_session(&[
        initialize(1),
        json!({"jsonrpc": "2.0", "id": 2, "method": "exit"}),
        semantic_tokens_full(3, URI),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(json!(2), -32601, "Method not found"),
            json!({"jsonrpc": "2.0", "id": 3, "result": {"data": []}}),
        ]
    );
}

// 不正なメッセージ

/// JSONとして読めないメッセージに解析エラーを返し、処理を続ける。
/// JSON RPC: -32700 | Parse error | Invalid JSON was received by the server. An error occurred on the server while parsing the JSON text.
/// JSON RPC: If there was an error in detecting the id in the Request object (e.g. Parse error/Invalid Request), it MUST be Null.
/// そのあとも処理を続けることは、仕様では決まっていない。
#[test]
fn invalid_json_returns_parse_error_and_session_continues() {
    let mut input = b"Content-Length: 6\r\n\r\n{oops}".to_vec();
    write_payload_as_json(&mut input, initialize(1)).unwrap();

    let session = run_session_with_input(&input);

    assert_eq!(
        session.replies,
        [
            error_reply(Value::Null, -32700, "Parse error"),
            initialize_reply(1),
        ]
    );
}

/// request・notification・responseのどれでもないメッセージに、不正なrequestというエラーを返す。
/// JSON RPC: -32600 | Invalid Request | The JSON sent is not a valid Request object.
/// JSON RPC: It MUST be the same as the value of the id member in the Request Object.
#[test]
fn message_without_method_result_or_error_returns_invalid_request() {
    let session = run_session(&[initialize(1), json!({"jsonrpc": "2.0", "id": 2})]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(json!(2), -32600, "Invalid Request"),
        ]
    );
}

/// `"id": null` のdidOpenを、notificationとして処理する。
/// JSON RPC: The use of Null as a value for the id member in a Request object is discouraged, because this specification uses a value of Null for Responses with an unknown id. Also, because JSON-RPC 1.0 uses an id value of Null for Notifications this could cause confusion in handling.
/// LSP: id: integer | string;
/// requestの `id` に `null` は使えないので、requestとしては扱わない。notificationとして扱うのは、Zedに合わせた設計（`crates/lsp/src/lsp.rs` の `NotificationOrRequest`）。
#[test]
fn did_open_with_null_id_is_processed_as_notification() {
    let session = run_session(&[
        initialize(1),
        json!({
            "jsonrpc": "2.0",
            "id": null,
            "method": "textDocument/didOpen",
            "params": {"textDocument": {"uri": URI, "languageId": "markdown", "version": 1, "text": "A\u{3000}B"}}
        }),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            publish_diagnostics(1, json!([full_width_space_diagnostic(0, 1)])),
        ]
    );
}

/// `id` が数値・文字列・`null` のどれでもないメッセージに、`id` を `null` にして不正なrequestというエラーを返す。
/// JSON RPC: An identifier established by the Client that MUST contain a String, Number, or NULL value if included.
/// JSON RPC: -32600 | Invalid Request | The JSON sent is not a valid Request object.
/// JSON RPC: If there was an error in detecting the id in the Request object (e.g. Parse error/Invalid Request), it MUST be Null.
#[test]
fn did_open_with_boolean_id_returns_invalid_request() {
    let session = run_session(&[
        initialize(1),
        json!({
            "jsonrpc": "2.0",
            "id": true,
            "method": "textDocument/didOpen",
            "params": {"textDocument": {"uri": URI, "languageId": "markdown", "version": 1, "text": "A\u{3000}B"}}
        }),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            error_reply(Value::Null, -32600, "Invalid Request"),
        ]
    );
}

// 終了

/// shutdownに、`null` の結果を返す。
/// LSP: result: null
#[test]
fn shutdown_returns_null_result() {
    let session = run_session(&[initialize(1), shutdown(2)]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            json!({"jsonrpc": "2.0", "id": 2, "result": null}),
        ]
    );
}

/// shutdown後のrequestに、不正なrequestというエラーを返す。
/// LSP: If a server receives requests after a shutdown request those requests should error with `InvalidRequest`.
#[test]
fn request_after_shutdown_returns_invalid_request() {
    let session = run_session(&[initialize(1), shutdown(2), semantic_tokens_full(3, URI)]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            json!({"jsonrpc": "2.0", "id": 2, "result": null}),
            error_reply(json!(3), -32600, "Invalid Request"),
        ]
    );
}

/// shutdown後のnotificationは、無視する。
/// 仕様では決まっていない。LSPは、shutdownのあとに `exit` 以外の通知を送ることをクライアントに禁じているだけで、届いたときの扱いは定めていない。
#[test]
fn notification_after_shutdown_is_ignored() {
    let session = run_session(&[initialize(1), shutdown(2), did_open(1, "A\u{3000}B")]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            json!({"jsonrpc": "2.0", "id": 2, "result": null}),
        ]
    );
}

/// shutdown後のexitで、成功として終わる。
/// LSP: The server should exit with `success` code 0 if the shutdown request has been received before; otherwise with `error` code 1.
/// このテストが確かめるのは `run_lsp_session` の戻り値まで。終了コードへの変換は `main` が行い、ここでは確かめていない。
#[test]
fn exit_after_shutdown_ends_session_with_success() {
    let session = run_session(&[initialize(1), shutdown(2), exit()]);

    assert!(session.succeeded);
}

/// shutdownなしのexitで、失敗として終わる。
/// LSP: The server should exit with `success` code 0 if the shutdown request has been received before; otherwise with `error` code 1.
/// 終了コードへの変換は、上と同じく確かめていない。
#[test]
fn exit_without_shutdown_ends_session_with_failure() {
    let session = run_session(&[initialize(1), exit()]);

    assert!(!session.succeeded);
}

/// 初期化前のexitで、何も出力せずに失敗として終わる。
/// LSP: Notifications should be dropped, except for the exit notification. This will allow the exit of a server without an initialize request.
/// LSP: The server should exit with `success` code 0 if the shutdown request has been received before; otherwise with `error` code 1.
/// JSON RPC: The Server MUST NOT reply to a Notification, including those that are within a batch request.
#[test]
fn exit_before_initialize_ends_session_with_failure() {
    let session = run_session(&[exit()]);

    assert!(!session.succeeded);
    assert!(session.replies.is_empty());
}

/// exitのあとのメッセージは、処理しない。
/// LSP: A notification to ask the server to exit its process.
#[test]
fn messages_after_exit_are_not_processed() {
    let session = run_session(&[
        initialize(1),
        shutdown(2),
        exit(),
        semantic_tokens_full(3, URI),
    ]);

    assert_eq!(
        session.replies,
        [
            initialize_reply(1),
            json!({"jsonrpc": "2.0", "id": 2, "result": null}),
        ]
    );
}

/// exitがないまま入力が終わると、成功として終わる。
/// 仕様では決まっていない。
#[test]
fn end_of_input_without_exit_ends_session_with_success() {
    let session = run_session(&[initialize(1)]);

    assert!(session.succeeded);
}

/// `result` 付きのresponseには、何も返さない。
/// JSON RPC: When a rpc call is made, the Server MUST reply with a Response, except for in the case of Notifications.
/// responseに返事をしないことは、仕様に直接は書かれていない。返事が必要なのはrpc call（request）で、responseはrequestではない、という上の規定から導いている。
/// Zedも、対応するrequestがないresponseには何もしない（`crates/lsp/src/input_handler.rs`）。
#[test]
fn response_with_result_gets_no_reply() {
    let session = run_session(&[
        initialize(1),
        json!({"jsonrpc": "2.0", "id": 1, "result": null}),
    ]);

    assert_eq!(session.replies, [initialize_reply(1)]);
}

/// `error` 付きのresponseには、何も返さない。
/// `response_with_result_gets_no_reply` と同じ。
#[test]
fn response_with_error_gets_no_reply() {
    let session = run_session(&[
        initialize(1),
        json!({"jsonrpc": "2.0", "id": 1, "error": {"code": -32601, "message": "Method not found"}}),
    ]);

    assert_eq!(session.replies, [initialize_reply(1)]);
}
