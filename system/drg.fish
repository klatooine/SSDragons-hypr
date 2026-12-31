# The greeting of a new terminal. ~/.config/fish/config.fish reads this file: whatever is
# written below that line wins.
function fish_greeting
    type -q drg; and drg hello 2>/dev/null
end

# Until the first command, the greeting follows the size of the window.
if status is-interactive
    function __drg_resized --on-signal WINCH
        test -z "$(commandline)"; or return
        printf '\e[H\e[2J\e[3J'
        fish_greeting
        commandline -f repaint
    end
    function __drg_used --on-event fish_preexec
        functions -e __drg_resized __drg_used
    end
end
