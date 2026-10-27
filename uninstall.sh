#!/usr/bin/env sh
# 卸载 env-vault：移除二进制、ev 软链、各 shell/systemd 接线与 fish 集成文件。
# 默认保留密钥库（$XDG_DATA_HOME/env-vault）；加 --purge 一并删除（不可恢复，请先备份）。
set -eu

PURGE=0
[ "${1:-}" = "--purge" ] && PURGE=1

BIN_DST="$HOME/.local/bin"
FISH_DST="$HOME/.config/fish"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/env-vault"
BEGIN="# >>> env-vault >>>"
END="# <<< env-vault <<<"

rm_symlink() {
    # 仅删除符号链接，绝不碰用户的普通文件
    if [ -L "$1" ]; then
        rm -f "$1"
        echo ">> 删除软链 $1"
    fi
}

rm_rc_block() {
    # 删除 rc 文件中 BEGIN/END 之间的托管块（含标记行）
    [ -f "$1" ] || return 0
    if grep -qF "$BEGIN" "$1"; then
        tmp=$(mktemp)
        awk -v b="$BEGIN" -v e="$END" '
            index($0, b) == 1 { skip = 1; next }
            index($0, e) == 1 { skip = 0; next }
            skip != 1 { print }
        ' "$1" > "$tmp"
        cat "$tmp" > "$1"
        rm -f "$tmp"
        echo ">> 移除 $1 中的 env-vault 托管块"
    fi
}

# 1) 二进制与 ev 短别名
if [ -f "$BIN_DST/env-vault" ] && [ ! -L "$BIN_DST/env-vault" ]; then
    rm -f "$BIN_DST/env-vault"
    echo ">> 删除二进制 $BIN_DST/env-vault"
fi
# ev 仅在指向 env-vault 时删除，避免误删同名的其他东西
if [ -L "$BIN_DST/ev" ]; then
    tgt=$(readlink "$BIN_DST/ev" || true)
    case "$tgt" in
        *env-vault) rm -f "$BIN_DST/ev"; echo ">> 删除软链 $BIN_DST/ev -> $tgt" ;;
    esac
fi

# 2) bash / zsh rc 托管块
rm_rc_block "$HOME/.bashrc"
rm_rc_block "$HOME/.zshrc"

# 3) systemd environment.d 全局软链
rm_symlink "$HOME/.config/environment.d/99-env-vault.conf"

# 4) fish 集成文件（install.sh 装的都是软链；integrate fish 手写的 conf.d 按标记识别）
for f in \
    "$FISH_DST/conf.d/env-vault.fish" \
    "$FISH_DST/functions/env-vault-load.fish" \
    "$FISH_DST/functions/env-vault-reload.fish" \
    "$FISH_DST/functions/env-vault-unload.fish" \
    "$FISH_DST/completions/env-vault.fish" \
    "$FISH_DST/completions/ev.fish"
do
    rm_symlink "$f"
done
# integrate fish 为纯二进制安装生成的普通文件（带托管标记）
manual_confd="$FISH_DST/conf.d/env-vault.fish"
if [ -f "$manual_confd" ] && [ ! -L "$manual_confd" ] && grep -qF "env-vault managed snippet" "$manual_confd"; then
    rm -f "$manual_confd"
    echo ">> 删除 $manual_confd"
fi
# fisher 清单条目（通过 fisher 安装的，也可直接 fisher remove overstart/env-vault）
if [ -f "$FISH_DST/fish_plugins" ] && grep -qF "overstart/env-vault" "$FISH_DST/fish_plugins"; then
    tmp=$(mktemp)
    grep -vF "overstart/env-vault" "$FISH_DST/fish_plugins" > "$tmp" || true
    cat "$tmp" > "$FISH_DST/fish_plugins"
    rm -f "$tmp"
    echo ">> 从 fish_plugins 移除 overstart/env-vault（fisher 用户可执行 fisher update 刷新）"
fi

# 5) 密钥库
if [ "$PURGE" -eq 1 ]; then
    if [ -d "$DATA_DIR" ]; then
        rm -rf "$DATA_DIR"
        echo ">> --purge: 已删除 $DATA_DIR"
    fi
else
    [ -d "$DATA_DIR" ] && echo ">> 保留密钥库 $DATA_DIR（确认不再需要可加 --purge 重跑）"
fi

echo ">> 完成。注意："
echo "   - 已打开的 shell 不受影响，新开 shell 即不再加载变量"
echo "   - systemd 用户服务需 systemctl --user daemon-reexec 并重启相关服务（或重新登录）"
# per-service drop-in 由用户手工创建，脚本不掌握清单，只做提示
if [ -d "$HOME/.config/systemd/user" ]; then
    drops=$(grep -rsl "env-vault/vault.env" "$HOME/.config/systemd/user" 2>/dev/null || true)
    if [ -n "$drops" ]; then
        echo "   - 以下 per-service drop-in 仍引用密钥库，请自行决定删除："
        echo "$drops" | sed 's/^/       /'
    fi
fi
