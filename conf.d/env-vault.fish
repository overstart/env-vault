# Fish 启动时自动加载 env-vault。
# 本机库为明文 dotenv，经 Rust 二进制转为 fish 语法管道注入，零口令、零外部加密进程。
# 二进制或密钥库不存在、导出失败时一律静默，绝不阻塞 shell 启动。
command -q env-vault 2>/dev/null
    and env-vault export --format fish 2>/dev/null | source
