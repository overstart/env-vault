# env-vault fish 集成层自测：conf.d 三态 + load/reload/unload。
# 依赖：已构建的 Rust 二进制（cargo build），fish 在 PATH 中。
# 用法: fish tests/selftest.fish
# 二进制在 workspace 根 target/ 下（rust/target 是旧布局遗留，仅作兜底）
set -l repo (dirname (status filename))/..
set -l bin $repo/target/debug/env-vault
if not test -x $bin
    set bin $repo/rust/target/debug/env-vault
end
if not test -x $bin
    echo "先执行: cargo build --manifest-path $repo/rust/Cargo.toml" >&2
    exit 1
end

set -g fails 0
set -l fishbin (command -s fish)
set -l tmp (mktemp -d)
set -gx HOME $tmp/home
set -gx XDG_DATA_HOME $tmp/data
set -gx PATH (dirname $bin) $PATH
set -gx ENV_VAULT_FILE

function check
    if not eval $argv[2..-1]
        echo "FAIL: $argv[1]" >&2
        set -g fails (math $fails + 1)
    else
        echo "ok: $argv[1]"
    end
end

# 1) 无库时 conf.d 静默
check "conf.d 无库静默" "fish -c 'source $repo/conf.d/env-vault.fish; true' 2>/tmp/err1; test ! -s /tmp/err1"

# 2) 建库 + set
$bin init >/dev/null
$bin set FOO bar >/dev/null
$bin set MULTI "a\nb" 2>/dev/null >/dev/null

# 3) conf.d 正常注入
set -l injected (fish -c 'source '"$repo"'/conf.d/env-vault.fish; echo $FOO')
check "conf.d 注入变量" "test '$injected' = bar"

# 4) load / unload / reload
set -l after_load (fish -c 'source '"$repo"'/functions/env-vault-load.fish; env-vault-load; echo $FOO')
check "env-vault-load" "test '$after_load' = bar"

set -l after_unload (fish -c 'source '"$repo"'/functions/env-vault-load.fish; source '"$repo"'/functions/env-vault-unload.fish; env-vault-load; env-vault-unload; set -q FOO[1]; and echo yes; or echo no')
check "env-vault-unload" "test '$after_unload' = no"

$bin set FOO new --force >/dev/null
set -l after_reload (fish -c 'source '"$repo"'/functions/env-vault-load.fish; source '"$repo"'/functions/env-vault-unload.fish; source '"$repo"'/functions/env-vault-reload.fish; env-vault-load; env-vault-reload; echo $FOO')
check "env-vault-reload 同步新值" "test '$after_reload' = new"

# 5) 无二进制（PATH 清空）时静默
check "conf.d 无二进制静默" "env PATH=/nonexistent HOME=$HOME $fishbin -c 'source $repo/conf.d/env-vault.fish; true' 2>/tmp/err5; test ! -s /tmp/err5"

rm -rf $tmp
if test $fails -gt 0
    echo "$fails 项失败" >&2
    exit 1
end
echo "全部通过"
