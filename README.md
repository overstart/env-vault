# env-vault

本机明文、边界 [age](https://github.com/C2SP/C2SP/blob/main/age.md) 加密的环境变量密钥箱：一个 Rust 单二进制（命令 `ev`，全称 `env-vault`）+ 一份 dotenv，登录任意 shell 即得变量，systemd user 服务零配置可读，离开本机时用 age 认证加密备份/迁移。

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

按顺序：PATH 上已存在则跳过 → 下载 GitHub Releases 预编译包（x86_64/aarch64 musl 静态链接）→ 无网络时 `cargo install --path rust` 本地编译。想强制升级可直接重跑下载/cargo 命令或删除旧二进制后再执行 install.sh。

其他方式：`cargo binstall env-vault`（发布版）；通过 fisher 安装只会得到 fish 集成片段，仍需另行安装二进制。

短别名 `ev` 由 install.sh 建为 `~/.local/bin/ev` 软链；用 cargo/binstall 安装的用户可自行 `ln -s $(command -v env-vault) ~/.local/bin/ev`。若提示找不到命令，把 `~/.local/bin` 加入 PATH（fish：`fish_add_path ~/.local/bin`）。

## 卸载

```sh
./uninstall.sh            # 卸载程序与接线，保留密钥库 vault.env
./uninstall.sh --purge    # 连同本机密钥库一并删除（不可恢复，先 ev export --format age 备份）
```

卸载内容：`~/.local/bin/env-vault` 与 `ev` 软链、bash/zsh rc 中的托管块、fish 集成文件（conf.d/functions/completions）与 fish_plugins 条目、`~/.config/environment.d/99-env-vault.conf`。脚本只删自己安装的符号链接与带托管标记的文件，同名的用户普通文件保留；per-service drop-in 是手工创建的，脚本不掌握清单，只会在结尾列出仍引用密钥库的 drop-in 路径由你自行处理。

卸载后：已打开的 shell 不受影响，新开 shell 不再加载变量；systemd 用户服务需 `systemctl --user daemon-reexec` 并重启相关服务（或重新登录）。仅想撤销 shell/systemd 接线而保留程序，见上文「撤销 integrate」。

## 快速开始

```fish
ev init                        # 创建本机明文库（不问口令）
ev set GITHUB_TOKEN            # 省略 VALUE，隐藏输入（不会进 history）
ev list                        # 列变量名，免口令
ev list --values               # 连值一起
ev integrate bash fish systemd # 一键接入（见下）
```

脚本里可用 stdin 传值，同样不留 history：`printf '%s' "$TOKEN" | ev set GITHUB_TOKEN`。默认路径是 `$XDG_DATA_HOME/env-vault/vault.env`（回退 `~/.local/share/env-vault/vault.env`），用 `ev path` 查看，用 `-f/--file` 或 `ENV_VAULT_FILE` 覆盖。

## 登录即有变量：三条消费链路

### bash / zsh（等价 source ~/.bashrc）

`ev integrate bash`（zsh 同理）会在 rc 文件写入幂等托管块：

```sh
test -f '/home/you/.local/share/env-vault/vault.env' && set -a && . '/home/you/.local/share/env-vault/vault.env' && set +a
```

canonical 文件就是标准 dotenv（`NAME='value'`，无 `export` 前缀），不装本工具也能 source。注意它以代码执行，文件由工具生成且权限 600；更保守可用 `eval "$(ev export --format sh)"`（解析器唯一权威，代价是依赖二进制）。

### fish

install.sh 或 fisher 已装好 conf.d 片段（`ev integrate fish` 发现文件已存在会跳过，不会覆盖已有集成文件）；只装二进制的手工安装可用它创建。片段内容：

```fish
command -q ev 2>/dev/null
    and ev export --format fish 2>/dev/null | source
```

手动控制：`env-vault-load`（当前窗口加载）、`env-vault-reload`（同步增删改）、`env-vault-unload`（移除本窗口变量）。

### systemd user 服务

两档可选：

1. **全局（推荐，等价 .bashrc 心智）**：`ev integrate systemd` 创建软链

   ```
   ~/.config/environment.d/99-env-vault.conf → ~/.local/share/env-vault/vault.env
   ```

   user manager 启动时读入，**所有 user 服务与图形会话应用**自动继承。改库后需重新登录或 `systemctl --user daemon-reexec`，已运行服务另需 restart。ssh 直登的 shell 不经 user manager，仍走上面的 rc 片段。

2. **最小权限（备选）**：单个服务 drop-in

   ```ini
   # ~/.config/systemd/user/<服务>.service.d/env-vault.conf
   [Service]
   EnvironmentFile=-%h/.local/share/env-vault/vault.env
   ```

   只对该服务暴露；改库后 restart 服务即生效。使用自定义 `ENV_VAULT_FILE` 路径时必须写绝对路径（systemd 不展开普通环境变量）。

含物理换行的值在 systemd EnvironmentFile/environment.d 中不受支持（systemd 限制），保存时会 warning；sh/fish 路径完整支持。

### 改库后何时生效

| 消费方式 | 生效方式 |
| --- | --- |
| bash/zsh rc 片段 | 新开 shell 自动；当前窗口再 `. ~/.local/share/env-vault/vault.env` |
| fish conf.d | 新开 shell 自动；当前窗口执行 `env-vault-reload` |
| systemd 全局（environment.d） | `systemctl --user daemon-reexec` 后**新启动**的服务生效；已运行服务另需 restart；或重新登录 |
| systemd per-service | 直接 `systemctl --user restart <服务>` |

### 撤销 integrate

- bash/zsh：删除 rc 文件中 `# >>> env-vault >>>` 与 `# <<< env-vault <<<` 之间的托管块；
- fish：删除 `~/.config/fish/conf.d/env-vault.fish`（通过 fisher 安装的由 fisher 卸载处理）；
- systemd：`rm ~/.config/environment.d/99-env-vault.conf`，再 `systemctl --user daemon-reexec` 并 restart 相关服务。

## 边界加密：备份、同步、换机

```fish
# 本机：导出加密副本（现场输两遍口令，产物可进 git/U 盘/云盘）
ev export --format age -o backup.age

# 新机：先 init 建本机库，再输口令导入
ev init
ev import backup.age
```

`backup.age` 是标准 age 格式，不装本工具也能解：`age -d backup.age`（在终端交互执行，口令从 TTY 输入）。其余导出格式：`dotenv`（默认）、`sh`（`export` 行，供 `eval`）、`fish`（`set -gx` 行）。

## 从旧版（vault.gpg）迁移

```fish
ev init                                                 # 先建本机明文库
ev import ~/.local/share/env-vault/vault.gpg            # 输旧库口令；本机需有 gpg
ev list                                                 # 核对键值
ev integrate bash zsh fish systemd
# 确认无误后自行删除旧材料（工具不会替你删密钥）：
rm ~/.local/share/env-vault/vault.gpg ~/.local/share/env-vault/vault.gpg.keys
rm ~/.config/fish/conf.d/00-env-vault-pass.fish
```

无 gpg 的机器可手工解密后导入明文：`gpg -d --pinentry-mode loopback vault.gpg > vault.env && ev init && ev import vault.env`。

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

全局选项：`-f, --file FILE`、`--passphrase PWD`、`-h, --help`。二进制全称为 `env-vault`，`ev` 是等价短别名（install.sh 创建软链），两者参数完全一致。环境变量：`ENV_VAULT_FILE`、`ENV_VAULT_PASSPHRASE`（仅 age 导出/导入）、`ENV_VAULT_LANG=zh|en`。

## 安全细节

- 写入走"同目录临时文件（出生即 0600）+ fsync + rename"，失败不动旧文件，无额外明文副本。
- 导入只做数据解析，**绝不 source/eval**：文件里写 `FOO='$(curl ...)'` 只会成为字面值。
- 命令行直接传 VALUE 会进 shell history，养成省略 VALUE 隐藏输入的习惯。
- 同理 `--passphrase PWD` 会短暂出现在进程列表（`ps`），脚本场景优先用环境变量 `ENV_VAULT_PASSPHRASE`，或在终端交互输口令。
- dotfiles/备份只放 `backup.age`；排除规则示例：

  ```gitignore
  # dotfiles 仓库
  .local/share/env-vault/
  ```

  Timeshift 等系统备份请在其配置中单独排除该目录。

## 开发

```sh
cargo test --manifest-path rust/Cargo.toml   # Rust 单测 + CLI 集成测试
fish tests/selftest.fish                      # fish 集成层行为
```

更多设计细节见 [docs/architecture.md](docs/architecture.md)。

---

# English

**env-vault** keeps a plaintext dotenv vault on the local machine (0600) and uses **age** encryption only for backups/transfer. The command is `ev` (full name `env-vault`, same arguments). Shells source the file directly; systemd user services read it via an environment.d symlink or EnvironmentFile.

- Install: `./install.sh` (existing binary on PATH is skipped → prebuilt musl download → `cargo install` fallback); runtime deps: none (age is embedded). `gpg` is needed only to migrate an old vault. `cargo binstall env-vault` also works; the `ev` symlink is created by install.sh only.
- Uninstall: `./uninstall.sh` removes the binary, `ev` symlink, rc managed blocks, fish integration files and the environment.d symlink, but keeps the vault; `--purge` also deletes `vault.env` (back up with `ev export --format age` first).
- Quickstart: `ev init`, `ev set NAME` (hidden prompt; or pipe via stdin), `ev integrate bash zsh fish systemd`.
- Consumers: bash/zsh source the dotenv directly; fish gets it via the binary (`env-vault-load/-reload/-unload` for manual control); systemd globally via `~/.config/environment.d/99-env-vault.conf` symlink (run `daemon-reexec`, restart running services), or per-service `EnvironmentFile=-%h/.local/share/env-vault/vault.env`.
- After edits: new shells pick them up automatically; for systemd run `systemctl --user daemon-reexec` and restart services. Undo `integrate` by deleting the `# >>> env-vault >>>` block in rc files and the environment.d symlink.
- Backups/new machine: `ev export --format age -o backup.age`; on the new machine run `ev init` **first**, then `ev import backup.age`. Standard age format — `age -d backup.age` decrypts without this tool.
- Threat model: local protection = file permissions + login + full-disk encryption; **exclude `$XDG_DATA_HOME/env-vault/` from every backup tool**; only `.age` exports leave the machine (AEAD tamper detection). Prefer `ENV_VAULT_PASSPHRASE` over `--passphrase` in scripts (process list).
- gpg migration: `ev init`, then `ev import vault.gpg` (enter old passphrase), verify with `list`, integrate, and remove old files yourself.
- Architecture: [docs/architecture.md](docs/architecture.md).
