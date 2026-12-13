# Halte reads the shared selection on each invocation.
# "command" bypasses shell functions. Rust execs the original CLI on PATH.
if (( ! $+aliases[codex] && ! $+functions[codex] )); then
    function codex { command halte __exec codex "$@" }
fi
if (( ! $+aliases[claude] && ! $+functions[claude] )); then
    function claude { command halte __exec claude "$@" }
fi
# Child processes cannot inspect functions in their parent shell.
if [[ ${functions[codex]-} == *'halte __exec codex'* ]]; then
    export HALTE_ZSH_CODEX=1
else
    unset HALTE_ZSH_CODEX
fi
if [[ ${functions[claude]-} == *'halte __exec claude'* ]]; then
    export HALTE_ZSH_CLAUDE=1
else
    unset HALTE_ZSH_CLAUDE
fi

# Only the parent shell can change its own selection.
if (( ! $+aliases[halte] && ! $+functions[halte] )); then
    function halte {
        local exports line code
        exports=$(command mktemp "${TMPDIR:-/tmp}/halte.XXXXXX") || return
        HALTE_EXPORT_FILE=$exports command halte "$@"
        code=$?
        while IFS= read -r line; do
            case "$line" in
                'export HALTE_'*|'unset HALTE_'*) eval "$line" ;;
            esac
        done < "$exports"
        command rm -f -- "$exports"
        return $code
    }
fi
