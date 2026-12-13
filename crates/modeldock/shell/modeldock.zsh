# ModelDock reads the shared selection on each invocation.
# "command" bypasses shell functions. Rust execs the original CLI on PATH.
if (( ! $+aliases[codex] && ! $+functions[codex] )); then
    function codex { command mdk __exec codex "$@" }
fi
if (( ! $+aliases[claude] && ! $+functions[claude] )); then
    function claude { command mdk __exec claude "$@" }
fi
# Child processes cannot inspect functions in their parent shell.
if [[ ${functions[codex]-} == *'mdk __exec codex'* ]]; then
    export MODELDOCK_ZSH_CODEX=1
else
    unset MODELDOCK_ZSH_CODEX
fi
if [[ ${functions[claude]-} == *'mdk __exec claude'* ]]; then
    export MODELDOCK_ZSH_CLAUDE=1
else
    unset MODELDOCK_ZSH_CLAUDE
fi

# Only the parent shell can change its own selection.
if (( ! $+aliases[mdk] && ! $+functions[mdk] )); then
    function mdk {
        if [[ ${1-} != use ]]; then
            command mdk "$@"
            return $?
        fi
        local selection
        selection=$(command mdk "$@") || return $?
        case "$selection" in
            '') return 0 ;;
            'export MODELDOCK_'*|'unset MODELDOCK_'*) eval "$selection" ;;
            *) print -r -- "$selection" ;;
        esac
    }
fi
