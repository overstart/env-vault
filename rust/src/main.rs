mod crypto;
mod dotenv;
mod integrate;
mod lang;
mod paths;
mod vault;

use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;

use age::secrecy::SecretString;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::ffi::OsString;

use crate::dotenv::{check_name, KV};
use crate::lang::t;
use crate::vault::Store;

#[derive(Parser)]
#[command(
    name = "env-vault",
    disable_help_flag = true,
    disable_version_flag = true,
    allow_external_subcommands = true
)]
struct Cli {
    #[arg(short = 'f', long, global = true)]
    file: Option<PathBuf>,

    #[arg(long, global = true)]
    passphrase: Option<String>,

    #[arg(short = 'h', long, global = true)]
    help: bool,

    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    Init {
        #[arg(long)]
        force: bool,
    },
    Set {
        name: String,
        value: Option<String>,
        #[arg(long)]
        force: bool,
    },
    Edit {
        name: String,
        value: Option<String>,
    },
    Get {
        name: String,
    },
    List {
        #[arg(long)]
        values: bool,
    },
    Rm {
        #[arg(long)]
        force: bool,
        names: Vec<String>,
    },
    Import {
        #[arg()]
        src: PathBuf,
        #[arg(long)]
        force: bool,
    },
    Export {
        #[arg(long, default_value = "dotenv")]
        format: String,
        #[arg(short = 'o', long)]
        output: Option<PathBuf>,
    },
    Integrate {
        targets: Vec<String>,
        /// For systemd target: write a per-service drop-in instead of the
        /// global environment.d symlink. Repeatable.
        #[arg(long = "service", value_name = "NAME")]
        services: Vec<String>,
    },
    Path,
    #[command(external_subcommand)]
    External(Vec<OsString>),
}

fn die(msg: &str) -> anyhow::Error {
    anyhow::anyhow!("{}", msg)
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("env-vault: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    if cli.help {
        print!("{}", lang::help_text());
        return Ok(());
    }
    let path = paths::vault_path(cli.file.clone());
    let Some(cmd) = cli.command else {
        eprint!("{}", lang::help_text());
        std::process::exit(1);
    };
    match cmd {
        Cmd::Init { force } => cmd_init(&path, force),
        Cmd::Set { name, value, force } => cmd_set(&path, &name, value, force, false),
        Cmd::Edit { name, value } => cmd_set(&path, &name, value, true, true),
        Cmd::Get { name } => cmd_get(&path, &name),
        Cmd::List { values } => cmd_list(&path, values),
        Cmd::Rm { names, force } => cmd_rm(&path, names, force),
        Cmd::Import { src, force } => cmd_import(&path, &src, force, cli.passphrase),
        Cmd::Export { format, output } => cmd_export(&path, &format, output, cli.passphrase),
        Cmd::Integrate { targets, services } => cmd_integrate(&path, targets, services),
        Cmd::Path => {
            println!("{}", path.display());
            Ok(())
        }
        Cmd::External(args) => {
            let name = args.first().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            eprintln!("env-vault: {} `{name}`", t().usage_unknown);
            std::process::exit(1);
        }
    }
}

fn read_value(arg: Option<String>) -> Result<String> {
    if let Some(v) = arg {
        return Ok(v);
    }
    if io::stdin().is_terminal() {
        let v = rpassword::prompt_password("Value: ").context(t().need_value)?;
        return Ok(v);
    }
    let mut buf = Vec::new();
    io::stdin().read_to_end(&mut buf)?;
    if buf.last() == Some(&b'\n') {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
    }
    String::from_utf8(buf).map_err(|_| die("值不是合法 UTF-8"))
}

fn warn_multiline(value: &str) {
    if value.contains('\n') {
        eprintln!("{}", t().multiline_warn);
    }
}

fn cmd_init(path: &std::path::Path, force: bool) -> Result<()> {
    if path.exists() && !force {
        return Err(die(&format!("{}{}", path.display(), t().init_exists)));
    }
    if path.exists() {
        eprintln!("{}{}", t().init_force_warn, path.display());
    }
    Store::default().save(path).context(t().init_fail)?;
    println!("{}{}", t().created_vault, path.display());
    if lang::is_zh() {
        println!("注意: 本机库为明文（权限 600），防护依赖登录态与全盘加密；离开本机请用 export --format age");
        println!("下一步: env-vault set NAME；env-vault integrate bash fish systemd");
    } else {
        println!("Note: local vault is plaintext (0600), protected by login + disk encryption; use `export --format age` to leave this machine");
        println!("Next: env-vault set NAME; env-vault integrate bash fish systemd");
    }
    Ok(())
}

fn cmd_set(path: &std::path::Path, name: &str, value: Option<String>, force: bool, edit: bool) -> Result<()> {
    if !check_name(name) {
        return Err(die(&format!("{}{}", t().bad_name, name)));
    }
    if !path.exists() {
        return Err(die(t().vault_missing));
    }
    let mut store = Store::load(path)?;
    let exists = store.map.contains_key(name);
    if edit && !exists {
        return Err(die(&format!("{}{}", name, t().not_exist)));
    }
    if exists && !force {
        return Err(die(&format!("{}{}", name, t().exists_need_force)));
    }
    let value = read_value(value)?;
    warn_multiline(&value);
    store.map.insert(name.to_string(), value);
    store.save(path)?;
    println!("{}{}", if edit { t().updated } else { t().saved }, name);
    Ok(())
}

fn cmd_get(path: &std::path::Path, name: &str) -> Result<()> {
    let store = Store::load(path)?;
    match store.map.get(name) {
        Some(v) => {
            println!("{v}");
            Ok(())
        }
        None => Err(die(&format!("{}{}", name, t().not_exist))),
    }
}

fn cmd_list(path: &std::path::Path, values: bool) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let store = Store::load(path)?;
    let pairs = store.pairs();
    let numbered = io::stdout().is_terminal();
    for (i, kv) in pairs.iter().enumerate() {
        if values {
            if numbered {
                print!("{}\t{}={}\n", i + 1, kv.name, dotenv::quote_posix(&kv.value));
            } else {
                print!("{}={}\n", kv.name, dotenv::quote_posix(&kv.value));
            }
        } else if numbered {
            println!("{}\t{}", i + 1, kv.name);
        } else {
            println!("{}", kv.name);
        }
    }
    Ok(())
}

fn cmd_rm(path: &std::path::Path, names: Vec<String>, force: bool) -> Result<()> {
    if names.is_empty() {
        return Err(die("用法: env-vault rm NAME..."));
    }
    if !check_names(&names) {
        return Err(die("存在非法变量名"));
    }
    if !path.exists() {
        return Err(die(t().vault_missing));
    }
    let mut store = Store::load(path)?;
    if !force {
        for n in &names {
            if !store.map.contains_key(n) {
                return Err(die(&format!("{}{}（--force 忽略）", n, t().not_exist)));
            }
        }
    }
    for n in &names {
        store.map.remove(n);
    }
    store.save(path)?;
    println!("{}{}", t().deleted, names.join(" "));
    Ok(())
}

fn check_names(names: &[String]) -> bool {
    names.iter().all(|n| check_name(n))
}

fn detect_and_parse(text: &str) -> Result<Vec<KV>> {
    let looks_fish = text.lines().any(|l| {
        let t = l.trim_start();
        if t.is_empty() || t.starts_with('#') {
            return false;
        }
        let mut it = t.split_whitespace();
        it.next() == Some("set")
    });
    if looks_fish {
        dotenv::parse_fish_lines(text)
    } else {
        dotenv::parse_dotenv(text)
    }
}

fn ask_passphrase(confirm: bool) -> Result<SecretString> {
    let p1 = rpassword::prompt_password("Passphrase: ").context(t().need_value)?;
    if confirm {
        let p2 = rpassword::prompt_password("Confirm passphrase: ").context(t().need_value)?;
        if p1 != p2 {
            return Err(die("两次输入不一致"));
        }
        if p1.is_empty() {
            return Err(die("口令不能为空"));
        }
    }
    Ok(SecretString::from(p1))
}

fn cmd_import(
    path: &std::path::Path,
    src: &std::path::Path,
    force: bool,
    cli_pass: Option<String>,
) -> Result<()> {
    if !path.exists() {
        return Err(die(t().vault_missing));
    }
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("");
    let pairs = match ext {
        "age" => {
            let data = fs_read(src)?;
            let pass = match crypto::passphrase_from_env_or_flag(cli_pass) {
                Some(p) => p,
                None => ask_passphrase(false)?,
            };
            let plain = crypto::decrypt_age(&data, &pass).context(t().decrypt_failed)?;
            let text = String::from_utf8(plain).map_err(|_| die("解密内容不是 UTF-8 文本"))?;
            dotenv::parse_dotenv(&text)?
        }
        _ => {
            let text = fs::read_to_string(src)
                .with_context(|| format!("读取文件失败: {}", src.display()))?;
            detect_and_parse(&text)?
        }
    };

    let mut store = Store::load(path)?;
    let mut new_keys = Vec::new();
    for kv in pairs {
        if !check_name(&kv.name) {
            return Err(die(&format!("{}{}", t().bad_name, kv.name)));
        }
        match store.map.get(&kv.name) {
            Some(_) if !force => eprintln!("{}{}", t().skipped, kv.name),
            _ => {
                store.map.insert(kv.name.clone(), kv.value);
                new_keys.push(kv.name);
            }
        }
    }
    store.save(path)?;
    println!("{}{}", t().imported, new_keys.join(" "));
    Ok(())
}

fn fs_read(p: &std::path::Path) -> Result<Vec<u8>> {
    std::fs::read(p).with_context(|| format!("读取文件失败: {}", p.display()))
}

fn cmd_export(
    path: &std::path::Path,
    format: &str,
    output: Option<PathBuf>,
    cli_pass: Option<String>,
) -> Result<()> {
    if !path.exists() {
        return Err(die(t().vault_missing));
    }
    let store = Store::load(path)?;
    let pairs = store.pairs();
    match format {
        "dotenv" | "sh" | "fish" => {
            let body = match format {
                "sh" => dotenv::render_sh(&pairs),
                "fish" => dotenv::render_fish(&pairs),
                _ => dotenv::render_dotenv(&pairs),
            };
            if let Some(out) = output {
                vault::write_secret_file(&out, body.as_bytes())?;
                println!("{}{}", t().exported_to, out.display());
            } else {
                print!("{body}");
            }
            Ok(())
        }
        "age" => {
            let plain = dotenv::render_dotenv(&pairs);
            let pass = match crypto::passphrase_from_env_or_flag(cli_pass) {
                Some(p) => p,
                None => {
                    if io::stdin().is_terminal() {
                        ask_passphrase(true)?
                    } else {
                        return Err(die("非交互环境请用 --passphrase 或 ENV_VAULT_PASSPHRASE"));
                    }
                }
            };
            let blob = crypto::encrypt_age(plain.as_bytes(), pass).context(t().encrypt_failed)?;
            if let Some(out) = output {
                vault::write_secret_file(&out, &blob)?;
                println!("{}{}", t().exported_to, out.display());
            } else {
                io::stdout().write_all(&blob)?;
            }
            Ok(())
        }
        other => Err(die(&format!("{}{}", t().unknown_format, other))),
    }
}

fn cmd_integrate(
    path: &std::path::Path,
    targets: Vec<String>,
    services: Vec<String>,
) -> Result<()> {
    const VALID: [&str; 4] = ["bash", "zsh", "fish", "systemd"];
    if let Some(bad) = targets.iter().find(|t| !VALID.contains(&t.as_str())) {
        return Err(die(&format!("{}{}", t().integrate_bad_target, bad)));
    }
    let (changed, skipped, dropins) = integrate::run(&targets, &services, path)?;
    if !changed.is_empty() {
        println!("{}{}", t().integrate_done, changed.join(" "));
    }
    if !skipped.is_empty() {
        println!("{}{}", t().integrate_skip, skipped.join(" "));
    }
    if !dropins.is_empty() {
        for d in &dropins {
            println!("{} {}", t().systemd_dropin_written, d.display());
        }
        println!("{}", t().systemd_service_hint);
    } else if targets.iter().any(|x| x == "systemd") || targets.is_empty() {
        println!("{}", t().systemd_hint);
    }
    Ok(())
}
