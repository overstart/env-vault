# 加载密钥库到当前 shell。
# 用法: env-vault-load [FILE]
function env-vault-load
    set -l q
    set -q argv[1]; and set q --file $argv[1]
    env-vault $q export --format fish 2>/dev/null | source
end
