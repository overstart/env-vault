use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rand::Rng;

use crate::dotenv::{self, KV};

#[derive(Default)]
pub struct Store {
    pub map: BTreeMap<String, String>,
}

impl Store {
    pub fn from_text(text: &str) -> Result<Self> {
        let mut map = BTreeMap::new();
        for kv in dotenv::parse_dotenv(text).context("解析密钥库失败")? {
            map.insert(kv.name, kv.value);
        }
        Ok(Self { map })
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| format!("读取密钥库失败: {}", path.display()))?;
        Self::from_text(&text)
    }

    pub fn pairs(&self) -> Vec<KV> {
        self.map
            .iter()
            .map(|(name, value)| KV {
                name: name.clone(),
                value: value.clone(),
            })
            .collect()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .with_context(|| format!("创建目录失败: {}", dir.display()))?;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).ok();
        }
        let body = dotenv::render_dotenv(&self.pairs());
        atomic_write_600(path, body.as_bytes())
    }
}

/// 同目录临时文件（出生即 0600）+ fsync + rename；失败清理临时文件。
fn atomic_write_600(path: &Path, body: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut rng = rand::rng();
    let tmp: PathBuf = dir.join(format!(".tmp.{:08x}", rng.random::<u32>()));
    let do_write = || -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(body)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    };
    match do_write() {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e).with_context(|| format!("写入密钥库失败: {}", path.display()))
        }
    }
}

/// 以 0600 写出导出文件（加密或明文）。
pub fn write_secret_file(path: &Path, body: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new().recursive(true).create(dir).ok();
    }
    atomic_write_600(path, body)
}

#[allow(dead_code)]
pub fn open_exclusive_600(path: &Path) -> Result<File> {
    Ok(OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?)
}
