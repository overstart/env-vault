# 移除由密钥库管理的全部变量（键名直接读自明文库，免口令）。
# 用法: env-vault-unload [FILE]
function env-vault-unload
    set -l q
    set -q argv[1]; and set q --file $argv[1]
    set -l names (env-vault $q list 2>/dev/null)
    or return 0
    for n in $names
        set -e $n
    end
end
