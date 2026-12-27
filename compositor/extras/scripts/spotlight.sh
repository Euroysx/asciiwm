#!/bin/sh

XDG_DATA_DIRS="${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
FUZZEL_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/fuzzel"
touch "$FUZZEL_CACHE"

APPS_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/asciiwm-spotlight-apps.tsv"

app_dirs=$(printf '%s' "$HOME/.local/share:$XDG_DATA_DIRS" | tr ':' '\n' | sed 's|$|/applications|')
dirs_now=$(for dir in $app_dirs; do [ -d "$dir" ] && printf '%s\n' "$dir"; done)

display=$(mktemp)
lookup=$(mktemp)
tmp=""
trap 'rm -f "$display" "$lookup" "$tmp"' EXIT

rebuild=0
[ -f "$APPS_CACHE" ] || rebuild=1
if [ "$rebuild" = 0 ]; then
    [ "$dirs_now" = "$(cat "$APPS_CACHE.dirs" 2>/dev/null)" ] || rebuild=1
fi
if [ "$rebuild" = 0 ]; then
    stale=$(find $app_dirs -maxdepth 1 \( -type d -o -name '*.desktop' \) \
        -newer "$APPS_CACHE" 2>/dev/null | head -1)
    [ -n "$stale" ] && rebuild=1
fi
if [ "$rebuild" = 1 ]; then
    set --
    for dir in $dirs_now; do
        for f in "$dir"/*.desktop; do
            [ -f "$f" ] && set -- "$@" "$f"
        done
    done
    tmp=$(mktemp "$APPS_CACHE.XXXXXX")
    if [ "$#" -gt 0 ]; then
        awk -F= '
            function emit() {
                if (did == "" || name == "") return
                listable = !nodisp && (type == "" || type == "Application") && exec_line != ""
                print name "\t" icon "\t" exec_line "\t" did "\t" wmclass "\t" (listable ? 1 : 0)
            }
            FNR == 1 {
                emit()
                main = 0; nodisp = 0
                type = ""; name = ""; icon = ""; exec_line = ""; wmclass = ""
                did = FILENAME; sub(/.*\//, "", did)
            }
            /^\[Desktop Entry\]/ { main = 1; next }
            /^\[/                { main = 0; next }
            !main                { next }
            /^Name=/           && name == ""      { sub(/^Name=/, "");           name = $0 }
            /^Icon=/           && icon == ""      { sub(/^Icon=/, "");           icon = $0 }
            /^Exec=/           && exec_line == "" { sub(/^Exec=/, "");           exec_line = $0 }
            /^Type=/           && type == ""      { sub(/^Type=/, "");           type = $0 }
            /^StartupWMClass=/ && wmclass == ""   { sub(/^StartupWMClass=/, ""); wmclass = $0 }
            /^NoDisplay=true/ { nodisp = 1 }
            /^Hidden=true/    { nodisp = 1 }
            END { emit() }
        ' "$@" > "$tmp"
    else
        : > "$tmp"
    fi
    mv "$tmp" "$APPS_CACHE"
    printf '%s\n' "$dirs_now" > "$APPS_CACHE.dirs"
fi

asciiwm msg state --json 2>/dev/null \
    | jq -r '
        .Ok.State as $s |
        ( [$s.windows[] | select((.is_widget or .suspended) | not)]
          + $s.fullscreen + $s.pinned
          + [$s.windows[] | select(.suspended)] )
        | .[] | [(if .suspended then "s" else "w" end), .id, (if .app_id == "" then "\u001f" else .app_id end), .title] | @tsv' \
    | while IFS='	' read -r kind wid app_id title; do
        [ "$app_id" = "$(printf '\037')" ] && app_id=""
        row=$(TITLE="$title" awk -F'\t' -v id="$app_id" '
            $4 == id ".desktop" && exact == ""            { exact = $1 "\t" $2 }
            id != "" && index($4, id) && subm == ""       { subm = $1 "\t" $2 }
            id != "" && $5 == id && wm == ""              { wm = $1 "\t" $2 }
            END {
                best = exact != "" ? exact : subm != "" ? subm : wm
                if (best == "") best = id "\t" id
                split(best, b, "\t")
                if (b[2] == "") b[2] = id
                t = ENVIRON["TITLE"]
                gsub(/—|–/, "-", t)
                gsub(/‎|‏|⁨|⁩/, "", t)
                print b[1] "\t" b[2] "\t" t
            }' "$APPS_CACHE")
        app_name=${row%%	*}
        rest=${row#*	}
        icon=${rest%%	*}
        display_title=${rest#*	}
        [ "$kind" = "s" ] && mark="ᶻ" || mark="›"
        if [ -n "$display_title" ]; then
            printf '%s %s  %s\0icon\037%s\n' "$mark" "$display_title" "$app_name" "$icon" >> "$display"
        else
            printf '%s %s\0icon\037%s\n' "$mark" "$app_name" "$icon" >> "$display"
        fi
        printf '%s\t%s\n' "$kind" "$wid" >> "$lookup"
done

awk -F'\t' '$6 == 1 && !seen[$1]++' "$APPS_CACHE" \
  | awk -F'\t' -v cache="$FUZZEL_CACHE" '
        BEGIN {
            while ((getline line < cache) > 0) {
                n = split(line, a, "|")
                if (n == 2) count[a[1]] = a[2]
            }
        }
        { printf "%d\t%s\t%s\t%s\t%s\n", (count[$4]+0), $1, $2, $3, $4 }
    ' \
  | sort -t '	' -k1,1nr -k2,2f \
  | while IFS='	' read -r _count name icon exec_line did; do
      printf '%s\0icon\037%s\n' "$name" "$icon" >> "$display"
      printf 'a\t%s\t%s\n' "$did" "$exec_line" >> "$lookup"
done

[ -s "$display" ] || exit 0

selected=$(fuzzel --dmenu \
    --width=50 \
    --no-run-if-empty \
    --index \
    < "$display")

[ -z "$selected" ] && exit 0

line_num=$((selected + 1))
match=$(sed -n "${line_num}p" "$lookup")
kind=$(printf '%s' "$match" | cut -f1)

if [ "$kind" = "w" ]; then
    sel_id=$(printf '%s' "$match" | cut -f2)
    asciiwm msg focus --id "$sel_id"
elif [ "$kind" = "s" ]; then
    sel_id=$(printf '%s' "$match" | cut -f2)
    asciiwm msg focus --id "$sel_id"
    asciiwm msg relaunch --id "$sel_id"
else
    sel_did=$(printf '%s' "$match" | cut -f2)
    exec_line=$(printf '%s' "$match" | cut -f3-)
    tmp=$(mktemp)
    awk -F'|' -v d="$sel_did" '
        $1 == d { print $1 "|" ($2+1); found=1; next }
        { print }
        END { if (!found) print d "|1" }
    ' "$FUZZEL_CACHE" > "$tmp" && mv "$tmp" "$FUZZEL_CACHE"
    exec_clean=$(printf '%s' "$exec_line" | sed -E 's/%[fFuUdDnNickvm]//g; s/  +/ /g')
    setsid sh -c "$exec_clean" </dev/null >/dev/null 2>&1 &
fi
