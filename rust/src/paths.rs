use std::path::{Path, PathBuf};

/// 密钥库路径：--file > ENV_VAULT_FILE > $XDG_DATA_HOME/env-vault/vault.env（回退 ~/.local/share）。
pub fn vault_path(cli_file: Option<PathBuf>) -> PathBuf {
    if let Some(f) = cli_file {
        return f;
    }
    if let Ok(f) = std::env::var("ENV_VAULT_FILE") {
        if !f.is_empty() {
            return PathBuf::from(f);
        }
    }
    if let Some(dirs) = directories::ProjectDirs::from("", "", "env-vault") {
        return dirs.data_dir().join("vault.env");
    }
    if let Ok(home) = std::env::var("HOME") {
        return Path::new(&home).join(".local/share/env-vault/vault.env");
    }
    PathBuf::from("vault.env")
}
