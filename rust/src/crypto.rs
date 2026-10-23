//! 边界加密：age（scrypt 口令 + XChaCha20-Poly1305，AEAD）。
//! 旧 vault.gpg 的迁移路径 shell out gpg；日常路径不依赖任何外部加密工具。

use std::io::{BufReader, Read, Write};
use std::process::{Command, Stdio};

use age::secrecy::{ExposeSecret, SecretString};
use anyhow::{bail, Context, Result};

pub fn passphrase_from_env_or_flag(cli: Option<String>) -> Option<SecretString> {
    cli.map(SecretString::from)
        .or_else(|| std::env::var("ENV_VAULT_PASSPHRASE").ok().map(SecretString::from))
}

pub fn encrypt_age(plaintext: &[u8], passphrase: SecretString) -> Result<Vec<u8>> {
    let encryptor = age::Encryptor::with_user_passphrase(passphrase);
    let mut out = Vec::new();
    let mut w = encryptor.wrap_output(&mut out).context("初始化 age 加密失败")?;
    w.write_all(plaintext).context("写入 age 加密流失败")?;
    w.finish().context("完成 age 加密失败")?;
    Ok(out)
}

fn decrypt_inner<R: std::io::BufRead>(input: R, passphrase: &SecretString) -> Result<Vec<u8>> {
    let decryptor = age::Decryptor::new_buffered(input).context("age 头解析失败（口令错误或文件损坏）")?;
    match decryptor {
        age::Decryptor::Passphrase(d) => {
            let mut r = d
                .decrypt(passphrase, None)
                .context("age 解密失败（口令错误或副本被篡改）")?;
            let mut buf = Vec::new();
            r.read_to_end(&mut buf).context("读取 age 明文失败")?;
            Ok(buf)
        }
        _ => bail!("不支持的 age 接收者类型（仅支持 scrypt 口令加密）"),
    }
}

pub fn decrypt_age(ciphertext: &[u8], passphrase: &SecretString) -> Result<Vec<u8>> {
    // 兼容标准 age CLI 的二进制与 ASCII armor（-a）两种产物
    if ciphertext.starts_with(b"-----BEGIN AGE ENCRYPTED FILE-----") {
        let armored = age::armor::ArmoredReader::new(ciphertext);
        decrypt_inner(BufReader::new(armored), passphrase)
    } else {
        decrypt_inner(ciphertext, passphrase)
    }
}

/// 旧版 gpg 对称加密库迁移。gpg 缺失时给出手工命令。
pub fn gpg_decrypt(path: &std::path::Path, passphrase: Option<SecretString>) -> Result<Vec<u8>> {
    let mut cmd = Command::new("gpg");
    cmd.args(["-d", "--quiet", "--batch", "--yes", "--pinentry-mode", "loopback"]);
    if passphrase.is_some() {
        cmd.arg("--passphrase-fd").arg("0");
        cmd.stdin(Stdio::piped());
    }
    cmd.arg("--").arg(path);
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                anyhow::anyhow!(
                    "未找到 gpg，无法迁移旧库。可手工执行：\n  gpg -d --pinentry-mode loopback '{}' > vault.env\n然后再导入该明文文件",
                    path.display()
                )
            } else {
                anyhow::Error::new(e).context("启动 gpg 失败")
            }
        })?;
    if let Some(pass) = &passphrase {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = writeln!(stdin, "{}", pass.expose_secret());
        }
    }
    let output = child.wait_with_output().context("等待 gpg 失败")?;
    if !output.status.success() {
        bail!("gpg 解密失败（口令错误或文件损坏）");
    }
    Ok(output.stdout)
}
