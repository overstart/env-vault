//! 双语消息：ENV_VAULT_LANG > LC_ALL > LC_MESSAGES > LANG；zh* 中文，其余英文。

use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub struct Msg {
    pub created_vault: &'static str,
    pub init_exists: &'static str,
    pub init_force_warn: &'static str,
    pub init_fail: &'static str,
    pub saved: &'static str,
    pub updated: &'static str,
    pub deleted: &'static str,
    pub not_exist: &'static str,
    pub bad_name: &'static str,
    pub vault_missing: &'static str,
    pub exists_need_force: &'static str,
    pub decrypt_failed: &'static str,
    pub encrypt_failed: &'static str,
    pub exported_to: &'static str,
    pub imported: &'static str,
    pub skipped: &'static str,
    pub unknown_format: &'static str,
    pub usage_unknown: &'static str,
    pub multiline_warn: &'static str,
    pub integrate_done: &'static str,
    pub integrate_skip: &'static str,
    pub integrate_bad_target: &'static str,
    pub systemd_hint: &'static str,
    pub systemd_dropin_written: &'static str,
    pub systemd_service_hint: &'static str,
    pub need_value: &'static str,
}

const ZH: Msg = Msg {
    created_vault: "已创建密钥库: ",
    init_exists: " 已存在（--force 覆盖）",
    init_force_warn: "警告: 覆盖已有密钥库 ",
    init_fail: "初始化失败",
    saved: "已保存 ",
    updated: "已更新 ",
    deleted: "已删除: ",
    not_exist: " 不存在",
    bad_name: "非法变量名: ",
    vault_missing: "密钥库不存在，先运行 env-vault init",
    exists_need_force: " 已存在（--force 覆盖）",
    decrypt_failed: "解密失败（口令错误或文件损坏/被篡改）",
    encrypt_failed: "加密失败，原密钥库未改动",
    exported_to: "已导出到 ",
    imported: "已导入: ",
    skipped: "跳过已存在: ",
    unknown_format: "未知格式（fish|dotenv|sh|age）: ",
    usage_unknown: "未知命令，使用 -h 查看帮助",
    multiline_warn: "警告: 值含换行；systemd EnvironmentFile/environment.d 不支持多行值，仅 sh/fish 路径可用",
    integrate_done: "已接线: ",
    integrate_skip: "已存在，跳过: ",
    integrate_bad_target: "未知 integrate 目标（bash|zsh|fish|systemd）: ",
    systemd_hint: "提示: 重新登录或执行 systemctl --user daemon-reexec 后，新服务生效；已运行服务需 restart",
    systemd_dropin_written: "已写入 per-service drop-in:",
    systemd_service_hint: "提示: 执行 systemctl --user daemon-reload && systemctl --user restart <服务> 生效；密钥经 EnvironmentFile 进入进程环境，不出现在命令行(ps/systemctl status)",
    need_value: "需要变量值（无 TTY 时从 stdin 提供）",
};

const EN: Msg = Msg {
    created_vault: "Created vault: ",
    init_exists: " already exists (use --force to overwrite)",
    init_force_warn: "Warning: overwriting existing vault ",
    init_fail: "init failed",
    saved: "Saved ",
    updated: "Updated ",
    deleted: "Deleted: ",
    not_exist: " not found",
    bad_name: "Invalid variable name: ",
    vault_missing: "Vault does not exist; run `env-vault init` first",
    exists_need_force: " already exists (use --force to overwrite)",
    decrypt_failed: "Decryption failed (wrong passphrase, or file corrupted/tampered)",
    encrypt_failed: "Encryption failed; vault left untouched",
    exported_to: "Exported to ",
    imported: "Imported: ",
    skipped: "Skipped existing: ",
    unknown_format: "Unknown format (fish|dotenv|sh|age): ",
    usage_unknown: "Unknown command; see -h for help",
    multiline_warn: "Warning: value contains newlines; systemd EnvironmentFile/environment.d do not support multiline values (sh/fish only)",
    integrate_done: "Integrated: ",
    integrate_skip: "Already present, skipped: ",
    integrate_bad_target: "Unknown integrate target (bash|zsh|fish|systemd): ",
    systemd_hint: "Hint: log in again or run `systemctl --user daemon-reexec`; restart already-running services",
    systemd_dropin_written: "Wrote per-service drop-in:",
    systemd_service_hint: "Hint: run `systemctl --user daemon-reload && systemctl --user restart <service>`; keys are passed via EnvironmentFile into the process environment, not the command line (ps/systemctl status)",
    need_value: "Value required (provide via stdin when not on a TTY)",
};

fn detect_zh() -> bool {
    let v = std::env::var("ENV_VAULT_LANG")
        .ok()
        .or_else(|| std::env::var("LC_ALL").ok())
        .or_else(|| std::env::var("LC_MESSAGES").ok())
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default();
    v.to_ascii_lowercase().starts_with("zh")
}

pub fn is_zh() -> bool {
    detect_zh()
}

pub fn t() -> &'static Msg {
    static LANG: OnceLock<&'static Msg> = OnceLock::new();
    LANG.get_or_init(|| if detect_zh() { &ZH } else { &EN })
}

pub fn help_text() -> String {
    if detect_zh() {
        r#"env-vault — 本机明文、边界 age 加密的环境变量密钥库

用法: env-vault [-f FILE] [--passphrase PWD] <命令> [参数]

命令:
  init [--force]                      创建本机密钥库（明文 dotenv，600）
  set NAME [VALUE] [--force]          新增变量（省略 VALUE 时隐藏输入）
  edit NAME [VALUE]                   修改已有变量的值
  get NAME                            查看变量值
  list [--values]                     列出变量名（--values 连值一起）
  rm NAME... [--force]                删除变量
  import FILE [--force]               从 .env/.fish/.age 导入
  export [--format dotenv|sh|fish|age] [-o FILE]
  integrate [bash|zsh|fish|systemd]... 一键接入 shell 启动与 systemd
    systemd 可选 --service NAME[.service]（可重复）：只给指定服务写
    EnvironmentFile drop-in（最小权限，密钥不进命令行）；不带 --service
    则创建全局 environment.d 软链（所有用户服务/GUI 继承全部密钥）
  path                                显示密钥库路径

环境变量:
  ENV_VAULT_FILE              密钥库路径
  ENV_VAULT_PASSPHRASE        age 导出/导入口令（脚本化场景）
  ENV_VAULT_LANG              强制 zh|en
"#
        .to_string()
    } else {
        r#"env-vault — plaintext-local, age-encrypted environment variable vault

Usage: env-vault [-f FILE] [--passphrase PWD] <command> [args]

Commands:
  init [--force]                      Create local vault (plaintext dotenv, 0600)
  set NAME [VALUE] [--force]          Add variable (hidden prompt if VALUE omitted)
  edit NAME [VALUE]                   Update an existing variable
  get NAME                            Print a variable value
  list [--values]                     List variable names (--values includes values)
  rm NAME... [--force]                Remove variables
  import FILE [--force]               Import from .env/.fish/.age
  export [--format dotenv|sh|fish|age] [-o FILE]
  integrate [bash|zsh|fish|systemd]... Wire into shell startup / systemd
    systemd accepts --service NAME[.service] (repeatable): write a per-service
    EnvironmentFile drop-in (least privilege; keys stay off the command line).
    Without --service it creates the global environment.d symlink, exposing all
    keys to every user service and GUI app.
  path                                Print vault path

Environment:
  ENV_VAULT_FILE              Vault file path
  ENV_VAULT_PASSPHRASE        Passphrase for age export/import (scripted use)
  ENV_VAULT_LANG              Force zh|en
"#
        .to_string()
    }
}
