# ZEnkakuD

[日本語](README.md)

ZEnkakuD is a Zed extension that flags full-width spaces (`U+3000`) as you edit. It shows a warning by default and can highlight the space with a background color.

![A full-width space appears in a Rust comment as it is typed. Zed underlines and highlights the space and shows the warning on hover.](docs/demo.gif)

## Why ZEnkakuD?

A Japanese input method can insert a full-width space (`U+3000`, also called an ideographic space) when you press the space bar. In Zed, it is easy to mistake for an ordinary space (`U+0020`). Zed’s built-in whitespace settings expose a single space marker, leaving the two characters hard to distinguish while editing.

A full-width space between Tailwind classes, as in `class="flex　gap-4"`, makes the browser treat them as a single class name. The intended styles fail to apply.

Zed users have documented switching to fonts such as HackGen35 to make full-width spaces visible. The font draws a visible glyph for the character and changes the appearance of the entire buffer. ZEnkakuD flags each occurrence with a warning and an optional background color while keeping your chosen font.

Zenkaku, a VS Code extension for the same task, has documented use in Japanese-language developer communities.

- Independent installation guides on Qiita and Zenn published in different years.
- A developer’s published extension inventory listing `mosapride.zenkaku` as active.
- A VS Code workspace recommendations example and an automated setup recipe that include the extension.

### References

- [Japanese input in Zed](https://aipicks.jp/mag/zed-guide-2026)
- [Zed whitespace settings](https://zed.dev/docs/reference/all-settings#whitespace-map)
- [HTML `class` attribute](https://html.spec.whatwg.org/multipage/dom.html#classes)
- [HTML space-separated tokens](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#space-separated-tokens)
- [Masaaki Ota’s Zed font workaround](https://mohhh-ok.github.io/blog/posts/2025/12-02-zed%E5%85%A8%E8%A7%92%E3%82%B9%E3%83%9A%E3%83%BC%E3%82%B9%E3%82%92%E5%8F%AF%E8%A6%96%E5%8C%96%E3%81%99%E3%82%8B/)
- [HackGen35 setup notes on Zenn](https://zenn.dev/waddy/scraps/e0264638e429c8)
- [Zenkaku on the Visual Studio Marketplace](https://marketplace.visualstudio.com/items?itemName=mosapride.zenkaku)
- [Zenkaku installation guide on Qiita](https://qiita.com/yuzukaki/items/c93d0a312c251e731109)
- [Zenkaku installation guide on Zenn](https://zenn.dev/ryo18/articles/2ddd87d0afaa1f)
- [Active VS Code extensions on Qiita](https://qiita.com/zen7sky/items/24562eebc490535f0e83)
- [Workspace extension recommendations on Qiita](https://qiita.com/Wataru823/items/c6535c6f1c1645ea1327)
- [Automated VS Code setup recipe on GitHub](https://github.com/sin4auto/PowerShell-KittingScripts)

## Installation

You need Zed and a Rust toolchain installed through rustup, which includes Cargo. [Zed downloads](https://zed.dev/download) · [Rust installation guide](https://www.rust-lang.org/tools/install)

1. Get a local copy of this repository. From the directory containing `extension.toml`, run these commands.

   ```sh
   rustup target add wasm32-wasip2
   cargo install --locked --path server
   ```

2. Open Zed’s Command Palette with `Cmd+Shift+P` on macOS or `Ctrl+Shift+P` on Windows and Linux. Run `zed: install dev extension` and select the directory containing `extension.toml`. [Zed’s development extension guide](https://zed.dev/docs/extensions/developing-extensions)

Zed locates the `zenkakud-lsp` executable on `PATH`. If Zed cannot find it, set `lsp.zenkakud-lsp.binary.path` in Zed’s settings to the absolute path of the installed executable.

## 1. Full-width space warnings

Warnings are enabled by default for [supported languages](#supported-languages). When you open or edit a supported file, Zed underlines each full-width space. Hover over the underline to read `Full-width space (U+3000)`.

To disable warnings for a language, add `!zenkakud-lsp` to its `language_servers` list. This also disables the extension’s background highlighting for that language. The `"..."` entry keeps the other default language servers. [Zed’s language server settings](https://zed.dev/docs/configuring-languages)

For example, add the following to `.zed/settings.json` to disable ZEnkakuD for Markdown in the current project. Remove `!zenkakud-lsp` to enable it again.

```json
{
  "languages": {
    "Markdown": {
      "language_servers": ["!zenkakud-lsp", "..."]
    }
  }
}
```

To try it, create a `test.md` file in a project with ZEnkakuD enabled for Markdown and paste these two lines. Only the space on the second line should receive a warning.

```text
A B
A　B
```

## 2. Full-width space highlighting

Background highlighting is opt-in and works in the same [supported languages](#supported-languages) as warnings. Enable semantic tokens for each language you want to highlight and add a color rule for `zenkakuSpace` in your Zed user settings.

For example, run `zed: open settings file` from the Command Palette and add the following settings to highlight full-width spaces in Markdown. Choose any hex color that works with your theme. [Zed’s semantic token settings](https://zed.dev/docs/semantic-tokens)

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

Save the settings, open `test.md`, and run `editor: restart language server` if the highlighting does not update. With the sample above, only the second space should have a colored background.

- To turn off the background color across all languages while keeping warnings, remove the `zenkakuSpace` rule.
- To turn off semantic token highlighting for a particular language while keeping warnings, set `"semantic_tokens": "off"` for that language. This also disables semantic highlighting from other language servers for that language.

If the background color is missing, check that semantic tokens are enabled for the file’s language and that the `zenkakuSpace` rule is present in your user settings. Run `dev: open language server logs` to inspect requests and server errors. [Zed’s semantic token troubleshooting guide](https://zed.dev/docs/semantic-tokens#troubleshooting)

## Supported languages

Zed uses the language assigned to the file to determine whether the extension runs. ZEnkakuD detects full-width spaces anywhere in a supported file, including comments and strings. [Extension manifest](extension.toml)

| Zed language | Example file extensions |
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

## Tests

```sh
cargo test --locked --manifest-path server/Cargo.toml
```

## Limitations

- The language server reports warnings while background highlighting is active.
- Configuration is per language. Individual files in the same language share those settings.
