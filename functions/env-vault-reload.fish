# 先卸载再加载，使当前 shell 的变量与密钥库同步（含已删除的键）。
# 用法: env-vault-reload [FILE]
function env-vault-reload
    env-vault-unload $argv
    and env-vault-load $argv
end
