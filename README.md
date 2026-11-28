# ZEnkakuD

[English](README.en.md)

ZEnkakuDは、Zedで全角スペース（`U+3000`）を見つけやすくする拡張機能です。

![ZedでRustのコメント入力中に全角スペースが入り、下線と背景色、ホバー時の警告文が表示されるデモ](docs/demo.gif)


# 使い方
必要なもの
- zed
- rustup
- cargo

このリポジトリを手元に用意し、`extension.toml` があるディレクトリで以下を実行します。

```sh
rustup target add wasm32-wasip2
cargo install --locked --path server
```

Zedのコマンドパレット（Windowsは `Ctrl+Shift+P`、macOSは `Cmd+Shift+P`）で `zed: install dev extension` を実行し、`extension.toml` があるディレクトリを選びます。  
詳しくは、[Zedの開発用拡張のドキュメント](https://zed.dev/docs/extensions/developing-extensions) を参照してください。

## 1. 全角スペースの警告の表示
opt-outです。無効にしたい場合は、無効にしたい言語毎にoffにしてください。

対象ファイルを開いたときや編集中に全角スペースを検出し、該当箇所を下線と `Full-width space (U+3000)` の警告で示します。

対象ファイルの種類は[対応言語の一覧](#対応言語)を参照してください。

### ON・OFFの切り替え

- ONにするには、対象言語で `zenkakud-lsp` を有効にします。拡張の登録後、対応言語では既定で有効です。
- OFFにするには、対象言語の `language_servers` に `!zenkakud-lsp` を指定します。その言語では警告と強調表示が両方OFFになります。

例: MarkdownでZEnkakuDを無効にする
- `.zed/settings.json` に以下のように追記します

```json
{
  "languages": {
    "Markdown": {
      "language_servers": ["!zenkakud-lsp", "..."]
    }
  }
}
```

### 動作確認

Zedで `test.md` を作成し、次の2行を貼り付けます。

```text
A B
A　B
```

## 2. 全角スペースの強調表示
開発上の都合から、現時点ではopt-inの機能です。言語ごとに以下の設定を追加する必要があります。

全角スペースだけに背景色を付け、半角スペースと見分けやすくします。背景色はZedのユーザー設定で変更できます。

対象ファイルの種類は[対応言語の一覧](#対応言語)を参照してください。強調表示は、そのうちSemantic Tokensを有効にした言語で使えます。

### ON・OFFの切り替え

- ONにするには、対象言語で `"semantic_tokens": "combined"` を指定し、ユーザー設定に `zenkakuSpace` の背景色ルールを追加します。
- OFFにするには、対象言語で `"semantic_tokens": "off"` を指定します。その言語のSemantic Tokensがすべて無効になり、警告は引き続き表示されます。全言語でZEnkakuDの背景色だけを外すには、`zenkakuSpace` のルールを削除します。[ZedのSemantic Tokens設定](https://zed.dev/docs/semantic-tokens)


例: Markdownで背景の変更を追加する
コマンドパレット（Win:`Ctrl+Shift+P`、mac: `Cmd+Shift+P`）で `zed: open settings file` を実行し、次の設定をユーザー設定に追加します。

```json
{
  "languages": {
    "Markdown": {
      "semantic_tokens": "combined"
    }
  },
  "global_lsp_settings": {
    "semantic_token_rules": [
      {
        "token_type": "zenkakuSpace",
        "background_color": "#8A5919"
      }
    ]
  }
}
```

### 動作確認

設定を保存し、`test.md` を開いた状態で `editor: restart language server` を実行します。確認用の2行を貼り付けると、2行目の全角スペースだけに背景色が付きます。他の対応言語で使う場合は、`languages` の該当する言語にも `"semantic_tokens": "combined"` を設定します。

### 背景色が付かないとき

対象言語でSemantic Tokensが有効か、ユーザー設定に `zenkakuSpace` の色ルールがあるかを確認します。Zedからのリクエストやサーバーのエラーは、`dev: open language server logs` で確認できます。[ZedのSemantic Tokensのトラブルシューティング](https://zed.dev/docs/semantic-tokens)

## 対応言語

警告と強調表示は同じ言語に対応しています。対象かどうかはZedがファイルに割り当てた言語で決まります。コメントや文字列の中にある全角スペースも検出します。[拡張マニフェスト](extension.toml)

| Zedの言語名 | ファイルの例 |
| --- | --- |
| C | `.c` |
| C++ | `.cpp` |
| CSS | `.css` |
| Go | `.go` |
| HTML | `.html` |
| JavaScript | `.js` |
| JSON | `.json` |
| JSONC | `.jsonc` |
| Markdown | `.md` |
| Plain Text | `.txt` |
| Python | `.py` |
| Ruby | `.rb` |
| Rust | `.rs` |
| Shell Script | `.sh` |
| SQL | `.sql` |
| TOML | `.toml` |
| TSX | `.tsx` |
| TypeScript | `.ts` |
| Vue.js | `.vue` |
| YAML | `.yaml`, `.yml` |

## テスト

```sh
cargo test --locked --manifest-path server/Cargo.toml
```

# Limitation
以下の機能は後日サポート予定です
1. 警告をOFF/強調機能をONの状態は両立できません
2. 機能のON/OFFはファイルごとに指定できません

