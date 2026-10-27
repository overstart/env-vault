#!/usr/bin/env sh
# 安装 env-vault：Rust 二进制 + fish 集成文件软链（conf.d/functions/completions）。
# 二进制获取顺序：已安装则跳过 → 下载 GitHub Releases 预编译包（musl）→ cargo 本地编译。
set -eu

SRC=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
FISH_DST="$HOME/.config/fish"
BIN_DST="$HOME/.local/bin"
GITHUB_REPO="overstart/env-vault"

# 1) fish 集成文件（conf.d/functions/completions；bash/zsh/systemd 由 ev integrate 接线）
for d in conf.d functions completions; do
    mkdir -p "$FISH_DST/$d"
    for f in "$SRC"/$d/*.fish; do
        ln -sf "$f" "$FISH_DST/$d/$(basename "$f")"
    done
done

# 2) 二进制
install_build() {
    echo ">> 从源码编译（cargo）..."
    cargo install --path "$SRC/rust" --root "$HOME/.local" --force
    ln -sf "$BIN_DST/env-vault" "$BIN_DST/ev"
}

if command -v env-vault >/dev/null 2>&1; then
    echo ">> env-vault 已存在: $(command -v env-vault)，跳过二进制安装"
    [ -e "$BIN_DST/ev" ] || ln -sf "$(command -v env-vault)" "$BIN_DST/ev"
else
    mkdir -p "$BIN_DST"
    arch=$(uname -m)
    case "$arch" in
        x86_64)  triple=x86_64-unknown-linux-musl ;;
        aarch64|arm64) triple=aarch64-unknown-linux-musl ;;
        *) triple= ;;
    esac

    installed=0
    if [ -n "${triple:-}" ] && command -v curl >/dev/null 2>&1; then
        echo ">> 下载 $GITHUB_REPO 最新预编译包 ($triple) ..."
        url=$(curl -fsSL "https://api.github.com/repos/$GITHUB_REPO/releases/latest" 2>/dev/null \
            | grep -oE "https://[^\"]*env-vault-[^\"]*${triple}\.tar\.(xz|gz)" | head -n1 || true)
        if [ -n "${url:-}" ]; then
            tmp=$(mktemp -d)
            if curl -fsSL "$url" -o "$tmp/pkg.tar" && tar -xf "$tmp/pkg.tar" -C "$tmp"; then
                bin=$(find "$tmp" -type f -name env-vault | head -n1)
                if [ -n "$bin" ]; then
                    install -m 755 "$bin" "$BIN_DST/env-vault"
                    ln -sf "$BIN_DST/env-vault" "$BIN_DST/ev"
                    installed=1
                fi
            fi
            rm -rf "$tmp"
        else
            echo ">> 未找到发布包（可能尚未发 release）"
        fi
    fi

    if [ "$installed" -eq 0 ]; then
        if command -v cargo >/dev/null 2>&1; then
            install_build
        else
            echo ">> 安装失败：无预编译包且未安装 cargo。" >&2
            echo "   安装 Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2
            echo "   fish 集成文件已就绪，装好二进制后即可使用。" >&2
            exit 1
        fi
    fi
fi

echo ">> fish 集成文件已链接到 $FISH_DST"
echo ">> 完成。接下来："
echo "   1. env-vault init"
echo "   2. env-vault integrate bash zsh fish systemd   # 按需选择"
echo "   若 env-vault 命令找不到: fish_add_path $BIN_DST（或把 $BIN_DST 加入 PATH）"
