# How setup.sh looks: characters in a terminal, plain lines in a log. Sourced, not run.
# shellcheck shell=bash
# Only ASCII, so it is the same on a text console, over ssh and with any font.
# NO_COLOR or AWM_PLAIN=1 gives the plain lines everywhere.
fancy=0 colours=8 wide=80
if [[ -t 1 && ${TERM:-dumb} != dumb && -z ${NO_COLOR:-} && -z ${AWM_PLAIN:-} ]]; then
  fancy=1
  size=$(stty size </dev/tty 2>/dev/null) || size=''
  if [[ ${size#* } =~ ^[0-9]+$ ]] && ((${size#* } > 0)); then wide=${size#* }; fi
  case ${COLORTERM:-}${TERM:-} in *truecolor*|*24bit*|*256*|*foot*|*kitty*|*alacritty*|*ghostty*) colours=256 ;; esac
fi
((wide > 78)) && span=76 || span=$((wide - 2))
step_now=0 step_all=0 log=''

ink(){ # ink <256-colour number> <0-7 colour>
  if ((!fancy)); then return; fi
  if ((colours == 256)); then printf '\033[38;5;%sm' "$1"; else printf '\033[3%sm' "$2"; fi
}
teal=$(ink 86 6) blue=$(ink 75 4) dim=$(ink 243 7) gold=$(ink 215 3) red=$(ink 203 1)
plain=''; ((fancy)) && plain=$'\033[0m'

times(){ local s; printf -v s '%*s' "$2" ''; printf '%s' "${s// /$1}"; } # times <character> <how often>

LETTERS=(
  ' ###   ####  ####  ###  ###  #   #  #   #'
  '#   # #     #       #    #   #   #  ## ##'
  '#####  ###  #       #    #   # # #  # # #'
  '#   #     # #       #    #   ## ##  #   #'
  '#   # ####   ####  ###  ###  #   #  #   #'
)
banner(){ # a light runs once through the letters
  if ((!fancy)); then printf 'AsciiWm %s\n' "$1"; return; fi
  if ((wide < 46 || ${LINES:-24} < 16)); then printf '\n%s  AsciiWm %s%s\n' "$teal" "$1" "$plain"; return; fi
  local ramp='.:-=+*%@#' shades=(86 80 81 75 111 105) frame row x c out line k near twice=1
  ((wide >= 86)) && twice=2
  printf '\033[?25l\n'
  for ((frame = 0; frame < 15; frame++)); do
    out=''
    for ((row = 0; row < 5; row++)); do
      line=${LETTERS[row]} out+='  '
      for ((x = 0; x < ${#line}; x++)); do
        c=${line:x:1}
        if ((x % 7 == 0 && colours == 256)); then out+=$'\033[38;5;'${shades[x / 7]}m; fi
        if [[ $c == '#' ]]; then
          near=$((frame * 4 - x - row)) # columns the light is past this one
          if ((near < 0)); then k=0; elif ((near > 8)); then k=8; else k=$near; fi
          c=${ramp:k:1}
        fi
        ((twice == 2)) && c=$c$c
        out+=$c
      done
      out+=$'\n'
    done
    ((frame)) && printf '\033[5A'
    ((colours == 256)) || printf '%s' "$teal"
    printf '%s' "$out"
    sleep .035
  done
  printf '%s  %s\n\033[?25h' "$plain$dim" "an infinite canvas, drawn in characters   $1$plain"
}

step(){ # step <title>
  step_now=$((step_now + 1))
  if ((!fancy)); then printf '==> %s\n' "$1"; return; fi
  local head="+==[ $step_now of $step_all ]==[ $1 ]" rest
  rest=$((span - ${#head} - 1)); ((rest > 0)) || rest=0
  printf '\n%s+==[ %s of %s ]==[ %s%s%s ]%s+%s\n' "$teal" "$step_now" "$step_all" "$plain" "$1" "$teal" "$(times "=" "$rest")" "$plain"
}
say(){ if ((fancy)); then printf '  %s*%s %s\n' "$teal" "$plain" "$*"; else printf '==> %s\n' "$*"; fi; }
warn(){ printf '  %s[!]%s %s\n' "$gold" "$plain" "$*"; }
die(){ printf '\n  %s[x]%s %s\n' "$red" "$plain" "$*" >&2; exit 1; }

bar(){ # bar <done> <of> <words>
  if ((!fancy)); then return; fi
  local room=$((span - 36)) full words=$3
  ((room >= 10)) || room=10
  full=$(($1 * room / ($2 > 0 ? $2 : 1))); ((full <= room)) || full=$room
  printf '\r  %s[%s%s%s%s]%s %3s%%  %-22.22s' "$dim" "$teal" "$(times '#' "$full")" "$dim" "$(times . $((room - full)))" "$plain" \
    "$(($1 * 100 / ($2 > 0 ? $2 : 1)))" "$words"
}
bar_end(){ if ((fancy)); then printf '\r\033[K'; fi; }

quietly(){ # quietly <words> <command...>: its output goes to the log, and to the screen when it fails
  local words=$1 pid turn=0 status=0; shift
  if ((!fancy)); then "$@"; return; fi
  printf '\n--- %s\n' "$words" >> "$log"
  "$@" >> "$log" 2>&1 </dev/null & pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    printf '\r  %s%s%s %s' "$teal" "${WHEEL:turn++ % 4:1}" "$plain" "$words"
    sleep .1
  done
  wait "$pid" || status=$?
  printf '\r\033[K'
  if ((status)); then tail -n 25 "$log" >&2; return "$status"; fi
  say "$words"
}
WHEEL='|/-\'

card(){ # card <title> <line...>
  local title=$1 text rest; shift
  if ((!fancy)); then echo; printf '%s\n' "$title" "$@"; return; fi
  rest=$((span - ${#title} - 8)); ((rest > 0)) || rest=0
  printf '\n%s+==[ %s%s%s ]%s+%s\n' "$blue" "$plain" "$title" "$blue" "$(times "=" "$rest")" "$plain"
  for text in "$@"; do
    if ((${#text} > span - 4)); then printf '%s|%s %s\n' "$blue" "$plain" "$text"
    else printf '%s|%s %-*s %s|%s\n' "$blue" "$plain" $((span - 4)) "$text" "$blue" "$plain"; fi
  done
  printf '%s+%s+%s\n' "$blue" "$(times "=" $((span - 2)))" "$plain"
}
