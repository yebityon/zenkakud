use std::fs;
use zed_extension_api::{self as zed, settings::LspSettings};

const SERVER: &str = "zenkakud-lsp";
const REPOSITORY: &str = "yebityon/zenkakud";

struct ZenkakuD {
    cached_binary_path: Option<String>,
}

impl ZenkakuD {
    /// GitHub Releasesの最新版のサーバーを作業ディレクトリに用意し、そのパスを返す。
    fn downloaded_server_path(
        &mut self,
        language_server_id: &zed::LanguageServerId,
    ) -> zed::Result<String> {
        if let Some(path) = &self.cached_binary_path {
            if fs::metadata(path).is_ok_and(|stat| stat.is_file()) {
                return Ok(path.clone());
            }
        }

        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );
        let release = zed::latest_github_release(
            REPOSITORY,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )?;

        // 配布ファイルの名前と形式は、.github/workflows/release.yml に合わせる
        let (os, architecture) = zed::current_platform();
        let target = match (os, architecture) {
            (zed::Os::Mac, zed::Architecture::Aarch64) => "aarch64-apple-darwin",
            (zed::Os::Mac, zed::Architecture::X8664) => "x86_64-apple-darwin",
            (zed::Os::Linux, zed::Architecture::Aarch64) => "aarch64-unknown-linux-musl",
            (zed::Os::Linux, zed::Architecture::X8664) => "x86_64-unknown-linux-musl",
            (zed::Os::Windows, zed::Architecture::Aarch64) => "aarch64-pc-windows-msvc",
            (zed::Os::Windows, zed::Architecture::X8664) => "x86_64-pc-windows-msvc",
            (_, zed::Architecture::X86) => {
                return Err(format!("{SERVER} is not available for 32-bit x86"));
            }
        };
        let (archive, file_type, binary_name) = match os {
            zed::Os::Mac | zed::Os::Linux => (
                "tar.gz",
                zed::DownloadedFileType::GzipTar,
                SERVER.to_owned(),
            ),
            zed::Os::Windows => ("zip", zed::DownloadedFileType::Zip, format!("{SERVER}.exe")),
        };
        let asset_name = format!("{SERVER}-{target}.{archive}");
        let asset = release
            .assets
            .iter()
            .find(|asset| asset.name == asset_name)
            .ok_or_else(|| format!("{asset_name} is not in release {}", release.version))?;

        let version_dir = format!("{SERVER}-{}", release.version);
        let binary_path = format!("{version_dir}/{binary_name}");

        if !fs::metadata(&binary_path).is_ok_and(|stat| stat.is_file()) {
            zed::set_language_server_installation_status(
                language_server_id,
                &zed::LanguageServerInstallationStatus::Downloading,
            );
            zed::download_file(&asset.download_url, &version_dir, file_type)
                .map_err(|error| format!("failed to download {asset_name}: {error}"))?;
            zed::make_file_executable(&binary_path)?;
            remove_old_versions(&version_dir)?;
        }

        self.cached_binary_path = Some(binary_path.clone());
        Ok(binary_path)
    }
}

/// 作業ディレクトリから、`keep` 以外のバージョンのサーバーのディレクトリを消す。
fn remove_old_versions(keep: &str) -> zed::Result<()> {
    let entries = fs::read_dir(".")
        .map_err(|error| format!("failed to list the working directory: {error}"))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("failed to read a directory entry: {error}"))?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name != keep && name.starts_with(&format!("{SERVER}-")) {
            fs::remove_dir_all(entry.path())
                .map_err(|error| format!("failed to remove {name}: {error}"))?;
        }
    }
    Ok(())
}

impl zed::Extension for ZenkakuD {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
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

                let command = match path.or_else(|| worktree.which(SERVER)) {
                    Some(command) => command,
                    None => self.downloaded_server_path(language_server_id).map_err(|error| {
                        format!(
                            "{error}. Install {SERVER} on PATH or set lsp.{SERVER}.binary.path in Zed."
                        )
                    })?,
                };

                Ok(zed::Command { command, args, env })
            }
            id => Err(format!("unknown language server: {id}")),
        }
    }
}

zed::register_extension!(ZenkakuD);
