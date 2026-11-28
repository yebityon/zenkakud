use zed_extension_api::{self as zed, settings::LspSettings};

const SERVER: &str = "zenkakud-lsp";

struct ZenkakuD;

impl zed::Extension for ZenkakuD {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        language_server_id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        match language_server_id.as_ref() {
            SERVER => {
                let (path, args, env) = match LspSettings::for_worktree(SERVER, worktree)?.binary {
                    Some(binary) => (
                        binary.path,
                        binary.arguments.unwrap_or_default(),
                        binary.env.unwrap_or_default().into_iter().collect(),
                    ),
                    None => (None, Vec::new(), Vec::new()),
                };

                let command = path.or_else(|| worktree.which(SERVER)).ok_or_else(|| {
                    format!("Install {SERVER} on PATH or set lsp.{SERVER}.binary.path in Zed.")
                })?;

                Ok(zed::Command { command, args, env })
            }
            id => Err(format!("unknown language server: {id}")),
        }
    }
}

zed::register_extension!(ZenkakuD);
