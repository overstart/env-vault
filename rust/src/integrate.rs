//! `integrate`：把消费链路幂等接入用户环境。仅显式调用，不自动执行。

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

const BEGIN: &str = "# >>> env-vault >>>";
const END: &str = "# <<< env-vault <<<";

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("HOME 未设置"))
}

/// 在 rc 文件中以托管标记块幂等写入。
fn upsert_block(path: &Path, body_line: &str) -> Result<()> {
    let block = format!("{BEGIN}\n{body_line}\n{END}\n");
    if let Some(existing) = fs::read_to_string(path).ok() {
        if let (Some(a), Some(b)) = (existing.find(BEGIN), existing.find(END)) {
            let end_abs = b + END.len();
            let mut next = String::with_capacity(existing.len());
            next.push_str(&existing[..a]);
            next.push_str(&block);
            // 保留块之后的内容（跳过紧随的一个换行，避免空行累积）
            let mut rest = &existing[end_abs..];
            if let Some(stripped) = rest.strip_prefix('\n') {
                rest = stripped;
            }
            next.push_str(rest);
            fs::write(path, next)?;
            return Ok(());
        }
        let mut content = existing;
        if !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&block);
        fs::write(path, content)?;
    } else {
        if let Some(parent) = path.parent() {
            fs::DirBuilder::new().recursive(true).create(parent)?;
        }
        fs::write(path, block)?;
    }
    Ok(())
}

fn integrate_posix(rc: &Path, vault: &Path) -> Result<()> {
    let line = format!("test -f '{}' && set -a && . '{}' && set +a", vault.display(), vault.display());
    upsert_block(rc, &line)
}

fn fish_confd_content() -> &'static str {
    "# env-vault managed snippet; binary/missing vault fails silently.\n\
     if command -q ev 2>/dev/null\n\
         ev export --format fish 2>/dev/null | source\n\
     else\n\
         command -q env-vault 2>/dev/null\n\
             and env-vault export --format fish 2>/dev/null | source\n\
     end\n"
}

fn integrate_fish(_vault: &Path) -> Result<()> {
    let path = home()?.join(".config/fish/conf.d/env-vault.fish");
    // install.sh（或 fisher 等 fish 包管理方式）已提供该文件（可能是软链，直接写会穿透改仓库文件），已存在即跳过。
    if path.exists() || fs::symlink_metadata(&path).is_ok() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::DirBuilder::new().recursive(true).create(parent)?;
    }
    fs::write(&path, fish_confd_content())?;
    Ok(())
}

fn integrate_systemd(vault: &Path) -> Result<()> {
    let dir = home()?.join(".config/environment.d");
    fs::DirBuilder::new().recursive(true).create(&dir)?;
    let link = dir.join("99-env-vault.conf");
    if link.symlink_metadata().is_ok() {
        let meta = fs::symlink_metadata(&link)?;
        use std::os::unix::fs::MetadataExt;
        if (meta.mode() & 0o170000) == 0o120000 {
            fs::remove_file(&link)?;
        } else {
            bail!("{} 已存在且不是符号链接，请手工移除后重试", link.display());
        }
    }
    symlink(vault, &link)?;
    Ok(())
}

/// 规范化 systemd 单元名：允许 `agentmemory` 或 `agentmemory.service`，
/// 拒绝路径分隔符与空白，避免 `--service ../../etc/x` 写出用户目录。
fn normalize_service_name(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    let name = trimmed.strip_suffix(".service").unwrap_or(trimmed);
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.starts_with('.')
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '_' | '-' | '.'))
    {
        bail!("非法 systemd 服务名: {raw}（应为 name 或 name.service）");
    }
    Ok(format!("{name}.service"))
}

/// 为单个用户服务写 drop-in，通过 systemd 原生 EnvironmentFile 注入密钥，
/// 避免把变量放进 ExecStart argv（那会出现在 ps/cmdline/systemctl status）。
/// 文件用托管标记块包裹，vault 路径变化时重复执行可幂等更新。
fn integrate_systemd_service(vault: &Path, service: &str) -> Result<PathBuf> {
    let unit = normalize_service_name(service)?;
    let dropin_dir = home()?.join(".config/systemd/user").join(format!("{unit}.d"));
    fs::DirBuilder::new().recursive(true).create(&dropin_dir)?;
    let path = dropin_dir.join("10-env-vault.conf");
    let body = format!(
        "[Service]\n# env-vault managed; do not edit between markers\nEnvironmentFile=-{}\n",
        vault.display()
    );
    upsert_block(&path, &body)?;
    Ok(path)
}

const TARGETS: [&str; 4] = ["bash", "zsh", "fish", "systemd"];

fn posix_already_done(rc: &Path, vault: &Path) -> bool {
    let Ok(content) = fs::read_to_string(rc) else {
        return false;
    };
    let line = format!("test -f '{}' && set -a && . '{}' && set +a", vault.display(), vault.display());
    let Some(a) = content.find(BEGIN) else {
        return false;
    };
    let Some(b) = content.find(END) else {
        return false;
    };
    content[a..b].contains(&line)
}

/// 返回（发生变更的目标，已是目标状态的目标，生成的 drop-in 路径）。
pub fn run(
    targets: &[String],
    services: &[String],
    vault: &Path,
) -> Result<(Vec<String>, Vec<String>, Vec<PathBuf>)> {
    for t in targets {
        if !TARGETS.contains(&t.as_str()) {
            bail!("{}", t);
        }
    }
    let wanted = |name: &str| targets.is_empty() || targets.iter().any(|x| x == name);

    let vault = fs::canonicalize(vault).unwrap_or_else(|_| vault.to_path_buf());
    let h = home()?;
    let mut changed = Vec::new();
    let mut skipped = Vec::new();
    let mut dropins = Vec::new();

    let mut apply = |name: &str, already: bool, f: &dyn Fn() -> Result<()>| -> Result<()> {
        if !wanted(name) {
            return Ok(());
        }
        f()?;
        if already {
            skipped.push(name.to_string());
        } else {
            changed.push(name.to_string());
        }
        Ok(())
    };

    // 带 --service 时走最小权限：只生成 per-service drop-in，不创建把全部
    // 密钥注入所有用户服务/GUI 的全局 environment.d 软链。
    if !services.is_empty() {
        if !wanted("systemd") && !targets.is_empty() {
            bail!("--service 需配合 systemd 目标：env-vault integrate systemd --service <name>");
        }
        for svc in services {
            let unit = normalize_service_name(svc)?;
            let dropin = h
                .join(".config/systemd/user")
                .join(format!("{unit}.d"))
                .join("10-env-vault.conf");
            let already = dropin
                .try_exists()
                .ok()
                .unwrap_or(false)
                && fs::read_to_string(&dropin)
                    .map(|c| c.contains(&format!("EnvironmentFile=-{}", vault.display())))
                    .unwrap_or(false);
            let written = integrate_systemd_service(&vault, svc)?;
            dropins.push(written);
            if already {
                skipped.push(format!("systemd:{unit}"));
            } else {
                changed.push(format!("systemd:{unit}"));
            }
        }
        return Ok((changed, skipped, dropins));
    }

    if wanted("bash") {
        let rc = h.join(".bashrc");
        let already = posix_already_done(&rc, &vault);
        apply("bash", already, &|| integrate_posix(&rc, &vault))?;
    }
    if wanted("zsh") {
        let rc = h.join(".zshrc");
        let already = posix_already_done(&rc, &vault);
        apply("zsh", already, &|| integrate_posix(&rc, &vault))?;
    }
    if wanted("fish") {
        let p = h.join(".config/fish/conf.d/env-vault.fish");
        let already = fs::symlink_metadata(&p).is_ok();
        apply("fish", already, &|| integrate_fish(&vault))?;
    }
    if wanted("systemd") {
        let link = h.join(".config/environment.d/99-env-vault.conf");
        let already = fs::read_link(&link).is_ok_and(|t| t == vault);
        apply("systemd", already, &|| integrate_systemd(&vault))?;
    }

    Ok((changed, skipped, dropins))
}
