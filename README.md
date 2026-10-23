# env-vault

本机明文、边界 [age](https://github.com/C2SP/C2SP/blob/main/age.md) 加密的环境变量密钥库：一个 Rust 单二进制 + 一份 dotenv，登录任意 shell 即得变量，systemd user 服务零配置可读，离开本机时用 age 认证加密备份/迁移。

## 威胁模型（先读）

密钥在**本机是明文**（`~/.local/share/env-vault/vault.env`，权限 600，目录 700），与 `~/.netrc`、`~/.aws/credentials`、`~/.ssh/id_rsa` 同模型。本机安全靠：

- 文件系统权限（600/700）与用户登录态；
- **系统盘全盘加密（LUKS/fscrypt）**——没开全盘加密，设备失窃场景无防护；
- **所有备份/同步工具排除 `$XDG_DATA_HOME/env-vault/`**——Timeshift、云盘目录、NAS 备份代理不读 dotfiles 的 gitignore，必须单独排除。

离开本机（git/U 盘/云备份/换机）只用 `export --format age` 的加密副本（scrypt 口令 + XChaCha20-Poly1305，自带篡改检测，可用标准 `age`/`rage` CLI 独立解密）。想清楚再用：本工具不重复实现磁盘加密。

## 安装

依赖：Linux；**无运行时依赖**（age 已编译进二进制）。从旧版 gpg 库迁移时才需要 `gpg`。

```sh
./install.sh
```

按顺序：已安装跳过 → 下载 GitHub Releases 预编译包（x86_64/aarch64 musl 静态链接）→ 无网络时 `cargo install --path rust` 本地编译。

其他方式：`cargo binstall env-vault`（发布版）；fisher 安装只提供 fish 插件文件，仍需另行安装二进制。

## 快速开始

```fish
env-vault init                        # 创建本机明文库（不问口令）
env-vault set GITHUB_TOKEN            # 省略 VALUE，隐藏输入（不会进 history）
env-vault list                        # 列变量名，免口令
env-vault list --values               # 连值一起
env-vault integrate bash fish systemd # 一键接入（见下）
```

## 登录即有变量：三条消费链路

### bash / zsh（等价 source ~/.bashrc）

`env-vault integrate bash`（zsh 同理）会在 rc 文件写入幂等托管块：

```sh
test -f '/home/you/.local/share/env-vault/vault.env' && set -a && . '/home/you/.local/share/env-vault/vault.env' && set +a
```

canonical 文件就是标准 dotenv（`NAME='value'`，无 `export` 前缀），不装本工具也能 source。注意它以代码执行，文件由工具生成且权限 600；更保守可用 `eval "$(env-vault export --format sh)"`（解析器唯一权威，代价是依赖二进制）。

### fish

`env-vault integrate fish`（或 fisher 安装）在 conf.d 写入：

```fish
command -q env-vault 2>/dev/null
    and env-vault export --format fish 2>/dev/null | source
```

手动控制：`env-vault-load`、`env-vault-reload`、`env-vault-unload`。

### systemd user 服务

两档可选：

1. **全局（推荐，等价 .bashrc 心智）**：`env-vault integrate systemd` 创建软链

   ```
   ~/.config/environment.d/99-env-vault.conf → ~/.local/share/env-vault/vault.env
   ```

   user manager 启动时读入，**所有 user 服务与图形会话应用**自动继承。改库后需重新登录或 `systemctl --user daemon-reexec`，已运行的服务另需 restart。ssh 直登的 shell 不经 user manager，仍走上面的 rc 片段。

2. **最小权限（备选）**：单个服务 drop-in

   ```ini
   # ~/.config/systemd/user/<服务>.service.d/env-vault.conf
   [Service]
   EnvironmentFile=-%h/.local/share/env-vault/vault.env
   ```

   只对该服务暴露；改库后 restart 服务即生效。使用自定义 `ENV_VAULT_FILE` 路径时必须写绝对路径（systemd 不展开普通环境变量）。

含物理换行的值在 systemd EnvironmentFile/environment.d 中不受支持（systemd 限制），保存时会 warning；sh/fish 路径完整支持。

## 边界加密：备份、同步、换机

```fish
env-vault export --format age -o backup.age    # 现场输两遍口令，产物可进 git/U 盘/云盘
env-vault import backup.age                   # 新机输口令还原为本机明文
```

`backup.age` 是标准 age 格式，不装本工具也能解：`age -d backup.age`。其余导出格式：`dotenv`（默认）、`sh`（`export` 行）、`fish`（`set -gx` 行）。

## 从旧版（vault.gpg）迁移

```fish
env-vault import ~/.local/share/env-vault/vault.gpg   # 输旧库口令；本机需有 gpg
env-vault list                                          # 核对
env-vault integrate bash zsh fish systemd
# 确认无误后自行删除旧材料（工具不会替你删密钥）：
rm ~/.local/share/env-vault/vault.gpg ~/.local/share/env-vault/vault.gpg.keys
rm ~/.config/fish/conf.d/00-env-vault-pass.fish
```

无 gpg 的机器可手工解密后导入明文：`gpg -d --pinentry-mode loopback vault.gpg > vault.env && env-vault import vault.env`。

## 命令

| 命令 | 说明 |
| --- | --- |
| `init [--force]` | 创建本机密钥库 |
| `set NAME [VALUE] [--force]` | 新增变量（省略 VALUE 隐藏输入） |
| `edit NAME [VALUE]` | 修改变量 |
| `get NAME` | 查看值 |
| `list [--values]` | 列键名（`--values` 连值） |
| `rm NAME... [--force]` | 删除 |
| `import FILE [--force]` | 从 dotenv/fish/`.age`/旧 `.gpg` 导入 |
| `export [--format dotenv\|sh\|fish\|age] [-o FILE]` | 导出 |
| `integrate [bash\|zsh\|fish\|systemd]...` | 幂等接入；无参数对全部目标接线 |
| `path` | 显示库路径 |

全局选项：`-f, --file FILE`、`--passphrase PWD`、`-h, --help`。所有命令可用短别名 `ev`。环境变量：`ENV_VAULT_FILE`、`ENV_VAULT_PASSPHRASE`（仅 age 导出/导入）、`ENV_VAULT_LANG=zh|en`。

## 安全细节

- 写入走"同目录临时文件（出生即 0600）+ fsync + rename"，失败不动旧文件，无额外明文副本。
- 导入只做数据解析，**绝不 source/eval**：文件里写 `FOO='$(curl ...)'` 只会成为字面值。
- 命令行直接传 VALUE 会进 shell history，养成省略 VALUE 隐藏输入的习惯。
- dotfiles/备份只放 `backup.age`；排除规则示例：

  ```gitignore
  # dotfiles 仓库
  .local/share/env-vault/
  ```

  Timeshift 等系统备份请在其配置中单独排除该目录。

## 开发

```sh
cargo test --manifest-path rust/Cargo.toml   # Rust 单测 + CLI 集成测试
fish tests/selftest.fish                      # fish 插件行为
```

---

# English

**env-vault** keeps a plaintext dotenv vault on the local machine (0600) and uses **age** encryption only for backups/transfer. Shells source the file directly; systemd user services read it via environment.d or EnvironmentFile.

- Install: `./install.sh` (prebuilt musl binary → cargo fallback); runtime deps: none (age is embedded). `gpg` only needed to migrate an old vault.
- Quickstart: `env-vault init`, `env-vault set NAME` (hidden prompt), `env-vault integrate bash zsh fish systemd`.
- Threat model: local protection = file permissions + login + full-disk encryption; **exclude `$XDG_DATA_HOME/env-vault/` from all backup tools**; only `.age` exports leave the machine (standard age, decryptable with `age -d`, AEAD tamper detection).
- Migration from gpg: `env-vault import vault.gpg` (enter old passphrase), verify, integrate, then remove old files yourself.
