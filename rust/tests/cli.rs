use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn env(dir: &TempDir) -> Vec<(&'static str, String)> {
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();
    vec![
        ("HOME", dir.path().display().to_string()),
        ("ENV_VAULT_FILE", data.join("vault.env").display().to_string()),
        ("LANG", "C".to_string()),
    ]
}

fn cmd() -> Command {
    Command::cargo_bin("env-vault").unwrap()
}

#[test]
fn crud_and_permissions() {
    let dir = TempDir::new().unwrap();
    cmd().envs(env(&dir)).args(["init"]).assert().success();
    cmd().envs(env(&dir)).args(["init"]).assert().failure();
    cmd().envs(env(&dir)).args(["set", "FOO", "bar"]).assert().success();
    cmd().envs(env(&dir)).args(["set", "FOO", "x"]).assert().failure();
    cmd().envs(env(&dir)).args(["set", "FOO", "new", "--force"]).assert().success();
    cmd().envs(env(&dir)).args(["get", "FOO"]).assert().success().stdout("new\n");
    cmd().envs(env(&dir)).args(["set", "1BAD", "v"]).assert().failure();
    cmd().envs(env(&dir)).args(["rm", "FOO"]).assert().success();
    cmd().envs(env(&dir)).args(["list"]).assert().success().stdout("");

    let vault = dir.path().join("data/vault.env");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&vault).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(dir.path().join("data")).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}

#[test]
fn special_chars_roundtrip_all_formats() {
    let dir = TempDir::new().unwrap();
    cmd().envs(env(&dir)).args(["init"]).assert().success();
    let value = "a'b \"q\" $HOME ${X} $(touch no) C:\\t\nline2 # hash";
    cmd().envs(env(&dir))
        .args(["set", "SEC"])
        .write_stdin(format!("{value}\n"))
        .assert()
        .success()
        .stderr(predicate::str::contains("newlines"));
    cmd().envs(env(&dir)).args(["get", "SEC"]).assert().success().stdout(format!("{value}\n"));

    // sh eval 往返
    let out = cmd()
        .envs(env(&dir))
        .args(["export", "--format", "sh"])
        .output()
        .unwrap();
    let sh = String::from_utf8(out.stdout).unwrap();
    let probe = format!("{sh}\nprintf '%s' \"$SEC\"");
    let r = std::process::Command::new("sh").arg("-c").arg(probe).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&r.stdout), value);
}

#[test]
fn age_roundtrip_wrong_passphrase_tamper() {
    let dir = TempDir::new().unwrap();
    let age = dir.path().join("b.age");
    cmd().envs(env(&dir)).args(["init"]).assert().success();
    cmd().envs(env(&dir)).args(["set", "TOKEN", "s3cr3t"]).assert().success();

    let mut export = cmd();
    export
        .envs(env(&dir))
        .env("ENV_VAULT_PASSPHRASE", "pass")
        .args(["export", "--format", "age", "-o"]);
    export.arg(&age).assert().success();

    cmd().envs(env(&dir)).args(["rm", "TOKEN", "--force"]).assert().success();

    // 正确口令
    cmd().envs(env(&dir))
        .env("ENV_VAULT_PASSPHRASE", "pass")
        .args(["import"])
        .arg(&age)
        .assert()
        .success();
    cmd().envs(env(&dir)).args(["get", "TOKEN"]).assert().success().stdout("s3cr3t\n");

    // 错误口令
    cmd().envs(env(&dir))
        .env("ENV_VAULT_PASSPHRASE", "nope")
        .args(["import"])
        .arg(&age)
        .assert()
        .failure();

    // 篡改 → AEAD 拒绝
    let mut bytes = fs::read(&age).unwrap();
    let i = bytes.len() / 2;
    bytes[i] ^= 0xFF;
    let bad = dir.path().join("bad.age");
    fs::write(&bad, bytes).unwrap();
    cmd().envs(env(&dir))
        .env("ENV_VAULT_PASSPHRASE", "pass")
        .args(["import"])
        .arg(&bad)
        .assert()
        .failure();
}

#[test]
fn malicious_import_is_literal_data() {
    let dir = TempDir::new().unwrap();
    let marker = dir.path().join("pwned");
    let src = dir.path().join("x.env");
    fs::write(
        &src,
        format!("FOO='$(touch {})'\n", marker.display()),
    )
    .unwrap();
    cmd().envs(env(&dir)).args(["init"]).assert().success();
    cmd().envs(env(&dir)).args(["import"]).arg(&src).assert().success();
    cmd().envs(env(&dir)).args(["get", "FOO"]).assert().success();
    assert!(!marker.exists(), "导入内容被当代码执行了");
}

#[test]
fn help_exit_codes_and_contents() {
    cmd().args(["-h"]).assert().success().stdout(predicate::str::contains("integrate"));
    cmd().assert().failure();
    cmd().args(["nope"]).assert().failure();
    cmd().args(["-h"]).assert().success().stdout(predicate::str::contains("passwd").not());
}

#[test]
fn daily_commands_spawn_no_external_tools_with_empty_path() {
    let dir = TempDir::new().unwrap();
    let mut e = env(&dir);
    e.push(("PATH", "/nonexistent".to_string()));
    cmd().envs(e.clone()).args(["init"]).assert().success();
    cmd().envs(e.clone()).args(["set", "A", "b"]).assert().success();
    cmd().envs(e).args(["list"]).assert().success().stdout("A\n");
}

#[test]
fn integrate_is_idempotent() {
    let dir = TempDir::new().unwrap();
    cmd().envs(env(&dir)).args(["init"]).assert().success();
    cmd().envs(env(&dir)).args(["set", "X", "y"]).assert().success();
    cmd().envs(env(&dir)).args(["integrate", "bash", "systemd"]).assert().success();
    cmd().envs(env(&dir)).args(["integrate", "bash", "systemd"]).assert().success();

    let bashrc = fs::read_to_string(dir.path().join(".bashrc")).unwrap();
    assert_eq!(bashrc.matches("# >>> env-vault >>>").count(), 1);
    let link = dir.path().join(".config/environment.d/99-env-vault.conf");
    assert!(link.exists());

    // bash 直 source 可得变量
    let vault = dir.path().join("data/vault.env").display().to_string();
    let r = std::process::Command::new("sh")
        .env("HOME", dir.path())
        .arg("-c")
        .arg(format!(". '{vault}' && printf '%s' \"$X\""))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&r.stdout), "y");
}

#[test]
fn integrate_systemd_service_dropin() {
    let dir = TempDir::new().unwrap();
    cmd().envs(env(&dir)).args(["init"]).assert().success();
    cmd().envs(env(&dir)).args(["set", "X", "y"]).assert().success();

    // --service 生成 per-service drop-in，且不创建全局 environment.d 软链
    cmd()
        .envs(env(&dir))
        .args(["integrate", "systemd", "--service", "agentmemory"])
        .assert()
        .success()
        .stdout(predicate::str::contains("agentmemory.service"));

    let dropin = dir
        .path()
        .join(".config/systemd/user/agentmemory.service.d/10-env-vault.conf");
    let content = fs::read_to_string(&dropin).unwrap();
    let vault = dir.path().join("data/vault.env");
    assert!(content.contains("[Service]"));
    assert!(content.contains(&format!("EnvironmentFile=-{}", vault.display())));

    // 最小权限路径不应落地全局软链
    assert!(!dir.path().join(".config/environment.d/99-env-vault.conf").exists());

    // 重复执行幂等：仍只有一个托管块、文件不重复追加
    cmd()
        .envs(env(&dir))
        .args(["integrate", "systemd", "--service", "agentmemory.service"])
        .assert()
        .success();
    let content2 = fs::read_to_string(&dropin).unwrap();
    assert_eq!(content2.matches("# >>> env-vault >>>").count(), 1);
    assert_eq!(content2, content);

    // 可重复 --service 生成多个单元
    cmd()
        .envs(env(&dir))
        .args(["integrate", "systemd", "--service", "a.service", "--service", "b"])
        .assert()
        .success();
    assert!(dir
        .path()
        .join(".config/systemd/user/a.service.d/10-env-vault.conf")
        .exists());
    assert!(dir
        .path()
        .join(".config/systemd/user/b.service.d/10-env-vault.conf")
        .exists());

    // 拒绝路径穿越/非法服务名
    cmd()
        .envs(env(&dir))
        .args(["integrate", "systemd", "--service", "../evil"])
        .assert()
        .failure();
}
