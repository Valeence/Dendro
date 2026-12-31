umask 077
PATH=/usr/bin:/bin:/usr/sbin:/sbin
cd || exit 1
[ -d .ssh ] || mkdir .ssh || exit 1
f=.ssh/authorized_keys
if ! grep -qxF "$0" "$f" 2>/dev/null; then
[ -s "$f" ] && [ -n "$(tail -c 1 "$f")" ] && echo >>"$f"
printf "%s\n" "$0" >>"$f" || exit 1
fi
p=$(ssh-keyscan -t ed25519 localhost 2>/dev/null | ssh-keygen -lf - 2>/dev/null | cut -d " " -f 2)
if [ -z "$p" ]; then printf "\n%s\n\n" "$1"; exit 1; fi
for i in $(route -n get default 2>/dev/null | sed -n "s/.*interface: //p") en0 en1 en2 en3 en4 en5 en6 en7; do
a=$(ipconfig getifaddr "$i" 2>/dev/null) && [ -n "$a" ] && break
done
printf "\n%s  %s\n%s  %s\n%s  %s\n\n" "$2" "$a" "$3" "$(id -un)" "$4" "$p"
