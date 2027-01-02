# shellcheck shell=bash
# The screens of the installer: questions that take the whole terminal, and steps with
# their progress. Only bash, because it runs before anything is installed; and with its
# own colors, so that it reads the same whatever those of the terminal are.

UI_BACK=10 # what a question returns to go back to the previous one
LOG=/dev/null

if [[ "${TERM:-}" == linux ]]; then
  # The font of the plain console has little more than letters.
  UI_POINT='>' UI_ON='[x]' UI_OFF='[ ]' UI_THIS='(*)' UI_THAT='( )' UI_OK='ok' UI_BAD='!!' UI_FRAMES=('|' '/' '-' "\\") UI_UP='^' UI_DOWN='v'
else
  UI_POINT='›' UI_ON='■' UI_OFF='□' UI_THIS='●' UI_THAT='○' UI_OK='✓' UI_BAD='✗' UI_FRAMES=(⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏) UI_UP='↑' UI_DOWN='↓'
fi

UI_PAGE=$'\e[0;38;2;238;242;245;48;2;16;20;26m' # text, on the background
UI_MUTED=$'\e[38;2;166;180;194m'
UI_ACCENT=$'\e[38;2;189;168;255m'
UI_CHOSEN=$'\e[1;38;2;255;255;255;48;2;62;50;110m'

# Wide enough to read well, and never wider than the terminal.
ui_size() {
  read -r UI_ROWS UI_COLUMNS < <(stty size </dev/tty 2>/dev/null || echo 24 80)
  ((UI_ROWS > 0 && UI_COLUMNS > 0)) || UI_ROWS=24 UI_COLUMNS=80
  UI_WIDTH=$((UI_COLUMNS - 6 < 76 ? UI_COLUMNS - 6 : 76))
  UI_LEFT=$(((UI_COLUMNS - UI_WIDTH) / 2))
}

# ui_line STYLE TEXT: one line of the page, as wide as the column.
ui_line() {
  local text="${2:0:UI_WIDTH}"
  printf '%s\e[%dG%s%s%*s%s\e[K\n' "$UI_PAGE" "$((UI_LEFT + 1))" "$1" "$text" "$((UI_WIDTH - ${#text}))" "" "$UI_PAGE"
}

# The background goes to the terminal too, so that its margins do not stand out.
ui_open() { printf '\e[?1049h\e]11;#10141a\a\e[?25l%s\e[2J' "$UI_PAGE" >/dev/tty; }
ui_close() { printf '\e[0m\e]111\a\e[?25h\e[?1049l' >/dev/tty 2>/dev/null || true; }

# ui_ask KIND TITLE CURRENT [KEY TEXT]...
# KIND: one (a single answer), many (as many as you like; CURRENT is a list) or text.
# With an empty KEY, TEXT is the title of a section: it is drawn, but never chosen.
ui_ask() {
  local LC_ALL=C.UTF-8
  local kind="$1" title="$2" current="$3" keys=() texts=() ticked=() at=0 top=0 titles=0 i
  shift 3
  while (($#)); do
    keys+=("$1") texts+=("$2")
    if [[ -z "$1" ]]; then
      ticked+=(0) titles=$((titles + 1))
    elif [[ "$kind" == many ]]; then
      if [[ " $current " == *" $1 "* ]]; then ticked+=(1); else ticked+=(0); fi
    elif [[ "$1" == "$current" ]]; then
      at=$((${#keys[@]} - 1))
    fi
    shift 2
  done
  local count=${#keys[@]} key rest room head lines page mark style value="$current" hint gaps
  while ((at < count - 1)) && [[ -z "${keys[at]}" ]]; do at=$((at + 1)); done
  case "$kind" in
    one) hint="$(t "Arrows or j k to move · Enter to go on · Esc to go back")" ;;
    many) hint="$(t "Arrows or j k to move · Space to tick · Enter to go on · Esc to go back")" ;;
    *) hint="$(t "Enter to go on · Esc to go back")" ;;
  esac
  while true; do
    ui_size
    mapfile -t lines < <(fold -s -w "$UI_WIDTH" <<<"$title")
    head=$((${#lines[@]} + 5))
    room=$((UI_ROWS - head - 5))
    ((room >= 3)) || room=3
    ((room <= count)) || room=$count
    # A line before each section, if there is room for everything.
    gaps=0
    ((titles == 0 || UI_ROWS - head - 5 < count + titles - 1)) || gaps=$((titles - 1))
    ((at >= top)) || top=$at
    # The first of a section brings its title along.
    if ((at == top && at > 0)) && [[ -z "${keys[at - 1]}" ]]; then top=$((at - 1)); fi
    ((at < top + room)) || top=$((at - room + 1))
    page="$(
      printf '\e[H%s' "$UI_PAGE"
      # In the middle, a little above.
      for ((i = (UI_ROWS - head - room - gaps - 4) / 3; i > 0; i--)); do ui_line "" ""; done
      ui_line "$UI_ACCENT"$'\e[1m' "SSDragons-hypr${UI_STEP:+  $UI_STEP}"
      ui_line "" ""
      for i in "${lines[@]}"; do ui_line $'\e[1m' "$i"; done
      if [[ "$kind" == text ]]; then
        ui_line "" ""
        ui_line "$UI_CHOSEN" " $UI_POINT ${value}_"
      else
        # Above, which section the first line belongs to.
        mark="" i=$top
        while ((i > 0)) && [[ -n "${keys[i]}" ]]; do i=$((i - 1)); done
        ((i == top)) || [[ -n "${keys[i]}" ]] || mark="  ${texts[i]}"
        if ((top > 0)); then ui_line "$UI_MUTED" "   $UI_UP$mark"; else ui_line "" ""; fi
        for ((i = top; i < top + room; i++)); do
          if [[ -z "${keys[i]}" ]]; then
            ((gaps == 0 || i == 0)) || ui_line "" ""
            ui_line "$UI_ACCENT" "${texts[i]}"
            continue
          fi
          if [[ "$kind" == many ]]; then
            ((ticked[i])) && mark="$UI_ON" || mark="$UI_OFF"
          else
            ((i == at)) && mark="$UI_THIS" || mark="$UI_THAT"
          fi
          style=""
          if ((i == at)); then style="$UI_CHOSEN"; elif [[ "$kind" == many ]] && ((!ticked[i])); then style="$UI_MUTED"; fi
          ui_line "$style" " $mark  ${texts[i]}"
        done
        if ((top + room < count)); then ui_line "$UI_MUTED" "   $UI_DOWN"; else ui_line "" ""; fi
      fi
      ui_line "" ""
      while IFS= read -r i; do ui_line "$UI_MUTED" "$i"; done < <(fold -s -w "$UI_WIDTH" <<<"$hint")
    )"
    printf '%s\n\e[J' "$page" >/dev/tty
    IFS= read -rsn1 key </dev/tty || return 1
    if [[ "$key" == $'\e' ]]; then
      rest=""
      IFS= read -rsn2 -t 0.05 rest </dev/tty || true
      key+="$rest"
    fi
    if [[ "$kind" != text ]]; then
      case "$key" in k) key=$'\e[A' ;; j) key=$'\e[B' ;; esac
    fi
    case "$key" in
      $'\e' | $'\e[D') return "$UI_BACK" ;;
      "")
        case "$kind" in
          one) printf '%s' "${keys[at]}" ;;
          text) printf '%s' "$value" ;;
          many)
            value=""
            for ((i = 0; i < count; i++)); do ((!ticked[i])) || value+="${value:+ }${keys[i]}"; done
            printf '%s' "$value"
            ;;
        esac
        return 0
        ;;
      $'\e[A' | $'\eOA')
        for ((i = at - 1; i >= 0; i--)); do if [[ -n "${keys[i]}" ]]; then at=$i; break; fi; done ;;
      $'\e[B' | $'\eOB')
        for ((i = at + 1; i < count; i++)); do if [[ -n "${keys[i]}" ]]; then at=$i; break; fi; done ;;
      $'\x7f' | $'\b') [[ "$kind" != text ]] || value="${value%?}" ;;
      $'\e'*) ;;
      *)
        if [[ "$kind" == text ]]; then
          [[ "$key" == [[:cntrl:]] ]] || value+="$key"
        elif [[ "$kind" == many && "$key" == ' ' ]]; then
          ticked[at]=$((!ticked[at]))
        fi
        ;;
    esac
  done
}

# ui_questions FUNCTION...: one after the other, and back again with Esc.
ui_questions() {
  local n=0 way=1 code
  ui_open
  while ((n < $#)); do
    UI_STEP="$((n + 1))/$#"
    code=0
    "${@:n+1:1}" || code=$?
    case "$code" in
      0) way=1 ;;
      "$UI_BACK") way=-1 ;;
      # Those that do not apply here are skipped, whichever way one goes.
      "$UI_SKIP") ;;
      *) ui_close; return "$code" ;;
    esac
    ((n + way < 0)) && way=1 || n=$((n + way))
  done
  ui_close
}
UI_SKIP=11

# ── Progress ───────────────────────────────────────────────────────────────
ui_can_spin() { ((!DRY)) && [[ -t 1 && "$LOG" != /dev/null ]]; }

# Below the name of the step, the last line of what it is doing.
ui_spin() { # TITLE
  local n=0 started=$SECONDS last width
  printf '\e[?25l' >/dev/tty
  # Keys pressed meanwhile would break the drawing.
  stty -echo </dev/tty 2>/dev/null || true
  while kill -0 "$$" 2>/dev/null; do
    width=$(($(stty size </dev/tty 2>/dev/null | cut -d' ' -f2) - 6))
    last="$(tail -c 2000 "$LOG" 2>/dev/null | tr '\r' '\n' | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g' | tr -d '\000-\010\013-\037' | grep -v '^[[:space:]]*$' | tail -n1)" || last=""
    printf '\r\e[2K  \e[1;38;2;150;120;240m%s\e[0m \e[1m%s\e[0m  \e[2m%d:%02d\e[0m\n\e[2K    \e[2m%s\e[0m\e[A\r' "${UI_FRAMES[n++ % ${#UI_FRAMES[@]}]}" "$1" "$(((SECONDS - started) / 60))" "$(((SECONDS - started) % 60))" "${last:0:width > 0 ? width : 40}" >/dev/tty
    sleep 0.12
  done
}
ui_spin_end() { # MARK COLOR TITLE
  [[ -n "${UI_SPIN:-}" ]] || return 0
  { kill "$UI_SPIN" && wait "$UI_SPIN"; } 2>/dev/null || true
  UI_SPIN=""
  stty echo </dev/tty 2>/dev/null || true
  printf '\r\e[2K  \e[1;%sm%s\e[0m %s\n\e[2K\e[?25h' "$2" "$1" "$3" >/dev/tty
}

# step TITLE COMMAND...: what the command says goes to the log. If it fails, everything
# stops there: it must not be called where bash forgives failures (if, ||, &&).
step() {
  UI_TITLE="$1"
  shift
  if ! ui_can_spin; then
    bold "$UI_TITLE"
    "$@"
    return
  fi
  printf '\n=== %s\n' "$UI_TITLE" >>"$LOG"
  ui_spin "$UI_TITLE" &
  UI_SPIN=$!
  "$@" >>"$LOG" 2>&1 </dev/null
  ui_spin_end "$UI_OK" 32 "$UI_TITLE"
}

# optional TITLE COMMAND...: if it fails, it says so and goes on.
optional() {
  UI_TITLE="$1"
  shift
  if ! ui_can_spin; then
    say "$UI_TITLE"
    try "$UI_TITLE" "$@"
    return
  fi
  printf '\n=== %s\n' "$UI_TITLE" >>"$LOG"
  ui_spin "$UI_TITLE" &
  UI_SPIN=$!
  if "$@" >>"$LOG" 2>&1 </dev/null; then
    ui_spin_end "$UI_OK" 32 "$UI_TITLE"
  else
    ui_spin_end "$UI_BAD" 33 "$UI_TITLE"
    WARNINGS+=("$(tf "Not done: {}" "$UI_TITLE")")
  fi
}
