# 架构说明

本文说明 env-vault（命令 `ev`）的分层结构与作用机理。使用方法见 [README](../README.md)，威胁模型的取舍见下文第 1 节。

## 1. 核心设计：本机明文，边界加密

环境变量的消费方（登录 shell、systemd 服务）要求"零交互即可用"，这意味着解密凭证必须存在于本机。一旦凭证与密文同盘，静态加密不增加任何安全性——能读到凭证就能解密。因此：

- **本机唯一事实源是明文 dotenv**（`vault.env`，600/700 权限），防护交给文件系统权限、登录态和全盘加密（LUKS/fscrypt）。
- **加密只发生在文件离开本机的边界**：备份、同步、换机时导出为标准 age 文件，自带口令认证加密。

这与 `~/.netrc`、`~/.aws/credentials`、`~/.ssh/id_rsa` 的通行模型一致。

## 2. 分层架构

![分层架构](diagrams/01-layers.drawio.svg)

| 层 | 组成 | 职责 |
| --- | --- | --- |
| 消费层 | bash/zsh、fish、systemd user 服务、图形会话应用、cron/脚本 | 只读使用环境变量，不感知本工具存在（fish 除外） |
| 接入层 | rc 托管块、fish conf.d 管道、environment.d 软链、per-service drop-in | 把 `vault.env` 接到各消费方；全部由 `ev integrate` 幂等生成 |
| 工具层 | Rust 单二进制 `ev` | 管理命令、dotenv 解析/渲染、原子写入、age 加解密、接线 |
| 存储层 | `$XDG_DATA_HOME/env-vault/vault.env` | 本机唯一事实源，标准 dotenv 文本 |
| 边界层 | `backup.age`（可被标准 age/rage 解密）、旧 `vault.gpg`（仅迁移） | 文件离开本机时的唯一形态 |

关键设计：**接入层与存储层之间没有任何守护进程或解密服务**。bash/zsh 与 systemd 直接读文本文件，`ev` 二进制只在"管理"和"fish 语法适配"时才出现。

## 3. 三条消费链路的作用机理

![消费链路](diagrams/02-consumer-startup.drawio.svg)

### 3.1 为什么必须在 shell 进程内 source

环境变量只能由父进程单向继承给子进程，子进程无法回写父进程。所以 `ev export` 的输出必须由**当前 shell 自己**求值：

- bash/zsh：`set -a; . vault.env; set +a`。`set -a` 让随后赋值的变量自动 export，`.`（source）在当前 shell 进程内执行文件，此后启动的子进程都继承。此路径不依赖 `ev`——文件本身就是合法 shell 脚本。
- fish 语法不同（`set -gx`），不能直接 source dotenv，故由 conf.d 管道 `ev export --format fish | source` 做一次纯文本语法转换。二进制缺失或文件缺失时静默跳过，绝不阻塞 shell 启动。

### 3.2 systemd 为什么能早于终端拿到变量

`systemd --user` 在登录会话建立时（enable-linger 后开机时）启动，远早于用户打开终端；且它是 shell 的祖先，shell 无法反向给它注入环境。接入层因此不经过任何 shell：

- **全局档（environment.d 软链）**：user manager 启动时读取 `~/.config/environment.d/*.conf`，软链指向 vault.env，所有 user 服务与图形会话应用自动继承。改库后需 `systemctl --user daemon-reexec` 并重开/重启服务（或重新登录）。
- **最小权限档（drop-in）**：单个服务用 `EnvironmentFile=-%h/.local/share/env-vault/vault.env` 读取，变量只对该服务可见，改库后 restart 该服务即可。前导 `-` 表示文件缺失不报错。

两档都不需要前置 oneshot 单元、不需要 Requires/After，因为没有"先解密"这个动作。

### 3.3 canonical 格式的三栖约束

`NAME='value'`（无 `export` 前缀、POSIX 单引号转义、`'` → `'\''`）这一种文本必须同时被：POSIX shell（`.`）、systemd EnvironmentFile、environment.d 正确解析。fish 由二进制适配。这约束了存储格式的演进，也是含物理换行的值不被 systemd 支持的原因（保存时会 warning）。

## 4. 写入机理：原子替换与权限

![写入路径](diagrams/03-write-path.drawio.svg)

所有修改（set/edit/rm/import）的流程：读入并按**数据**解析（绝不 source/eval，导入文件中的 `$(...)` 只成为字面值）→ 修改键值表 → 全量渲染 → 同目录临时文件（`create_new`，出生即 0600，不存在先宽后窄的权限窗口）→ `fsync` → `rename` 原子替换。失败时删除临时文件，旧库保持可用。目录创建时权限 700，已存在目录不被改动。

## 5. 边界加密机理：age

![边界加密与迁移](diagrams/04-age-boundary.drawio.svg)

- 导出 `ev export --format age` 时现场输两遍口令，用 age 的 scrypt 口令派生 + XChaCha20-Poly1305（AEAD 认证加密）加密，产物是标准 age 文件，`age -d` / `rage -d` 可独立解密，不锁定本工具。
- 副本被翻转一个字节都会在解密时因完整性校验失败而被拒；错误口令同样失败，不输出任何明文。
- 换机流程：新机 `ev init` 先建本机库，再 `ev import backup.age` 输口令还原。
- 旧版 GPG 密钥库：`ev import vault.gpg` 仅在迁移时调用一次 `gpg -d`（gpg 是可选依赖，缺失时错误信息给出手工解密命令），解密后的旧 `set -gx` fish 行由内置解析器剥前缀转换。日常路径没有任何 gpg/age 外部进程。

## 6. integrate 接线机理

`ev integrate [bash|zsh|fish|systemd]...`（无参数=全部）负责生成第 3 节的接入物，全部幂等：

- bash/zsh：在 rc 文件中维护 `# >>> env-vault >>>` / `# <<< env-vault <<<` 托管块，重复执行只替换块内一行（写死 vault 绝对路径，不依赖 `ENV_VAULT_FILE`）。
- fish：conf.d 文件已存在（install.sh 或 fisher 提供）时跳过，避免沿软链覆盖已有集成文件；缺失时创建。
- systemd：`ln -sfn vault.env ~/.config/environment.d/99-env-vault.conf`，软链使改库后无需重新接线。
- init 与安装器都不自动接线；撤销方法见 README。

## 7. 文件与进程布局

```
$XDG_DATA_HOME/env-vault/
└── vault.env                     # 唯一事实源，600，目录 700

~/.bashrc / ~/.zshrc             # integrate 写入托管块
~/.config/fish/conf.d/env-vault.fish   # fish 集成文件软链（install.sh / fisher）
~/.config/environment.d/
└── 99-env-vault.conf -> vault.env     # integrate systemd（全局档）
~/.local/bin/ev -> env-vault     # 短别名（install.sh 创建）

backup.age                       # 用户自行导出的边界加密副本
```

运行期进程：仅在执行 `ev` 管理命令或 fish 启动管道时出现；systemd 与 bash/zsh 消费链路零额外进程。

## 8. 相关文档

- [README](../README.md)：安装、命令、消费方式、迁移、安全细节
- 规格变更：`openspec/changes/plaintext-local-vault/`（proposal/design/tasks）

> 四张图的可编辑源：[diagrams/architecture.drawio](diagrams/architecture.drawio)（draw.io 多页文档）；每个 `.drawio.svg` 也可直接拖回 draw.io 编辑。
