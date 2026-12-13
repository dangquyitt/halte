# ModelDock reads the shared selection on each invocation.
# "command" bypasses shell functions. Rust execs the original CLI on PATH.
if (( ! $+aliases[codex] && ! $+functions[codex] )); then
    function codex { command modeldock __exec codex "$@" }
fi
if (( ! $+aliases[claude] && ! $+functions[claude] )); then
    function claude { command modeldock __exec claude "$@" }
fi
# Child processes cannot inspect functions in their parent shell.
if [[ ${functions[codex]-} == *'modeldock __exec codex'* ]]; then
    export MODELDOCK_ZSH_CODEX=1
else
    unset MODELDOCK_ZSH_CODEX
fi
if [[ ${functions[claude]-} == *'modeldock __exec claude'* ]]; then
    export MODELDOCK_ZSH_CLAUDE=1
else
    unset MODELDOCK_ZSH_CLAUDE
fi
