# Adds one line to the authorized keys of the account that is signed in. Nothing else is changed.
set -eu
export LC_ALL=C PATH=/usr/bin:/bin:/usr/sbin:/sbin
umask 077
[ "$(uname -s)" = Darwin ] || exit 3
cd -P "$HOME"
[ ! -L .ssh ] || exit 1
[ -d .ssh ] || mkdir -m 700 .ssh
cd -P .ssh
file=authorized_keys
[ -O . ] && [ ! -L "$file" ] || exit 1
if [ -e "$file" ]; then
    [ -f "$file" ] && [ -O "$file" ] || exit 1
    grep -Fqx "$entry" "$file" && exit 0
    # The last key does not always end with a new line.
    if [ -s "$file" ] && [ -n "$(tail -c 1 "$file")" ]; then printf '\n' >> "$file"; fi
fi
printf '%s\n' "$entry" >> "$file"
