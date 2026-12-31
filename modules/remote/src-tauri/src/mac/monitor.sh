# Reads how the Mac is doing. It changes nothing and takes nothing from this PC.
export LC_ALL=C LANG=C PATH=/usr/bin:/bin:/usr/sbin:/sbin
[ "$(uname -s)" = Darwin ] || exit 3
printf 'os=%s\n' "$(sw_vers -productVersion)"
printf 'name=%s\n' "$(scutil --get ComputerName 2>/dev/null || hostname -s)"
printf 'host=%s\n' "$(scutil --get LocalHostName 2>/dev/null)"
printf 'chip=%s\n' "$(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"
printf 'cores=%s\n' "$(sysctl -n hw.logicalcpu)"
printf 'ram=%s\n' "$(sysctl -n hw.memsize)"
sysctl -n kern.boottime | awk -v now="$(date +%s)" -F'[=,]' 'NF>=3 {printf "uptime=%.0f\n", now-$2}'
pmset -g batt 2>/dev/null | awk -F'[\t;]' '/InternalBattery/ {print "battery=" $2 ";" $3; exit}'
# The network card this connection goes through, to be able to wake it.
ifconfig 2>/dev/null | awk -v here="$(printf '%s' "${SSH_CONNECTION:-}" | awk '{print $3}')" '
/^[^ \t]/ { card="" }
$1=="ether" { card=$2 }
$1=="inet" && $2==here && card!="" {
  for (i=3; i<NF; i++) if ($i=="broadcast") { print "wake=" card " " $(i+1); exit }
}'
# The first measure of top covers the time since the Mac started. Only the second one counts.
top -l 2 -s 1 -n 0 | awk '
/^CPU usage:/ {
  n++; idle=-1
  if ($7 ~ /^[0-9]+([.][0-9][0-9]?)?%$/ && $8=="idle") {
    idle=$7+0
    # top writes 5.07 as 5.7. The three parts then add up to more than 100.
    if ($7 ~ /[.][0-9]%$/ && ($3+0)+($5+0)+idle>100.03) idle=int(idle)+(idle-int(idle))/10
  }
}
END { if (n>=2 && idle>=0 && idle<=100) printf "cpu=%.2f\n", 100-idle }'
df -kP "$HOME" | awk '
NR==2 && $2 ~ /^[0-9]+$/ && $4 ~ /^[0-9]+$/ && $2>0 && $4<=$2 {
  printf "disk=%.0f\nfree=%.0f\n", $2*1024, $4*1024
}'
vm_stat 2>/dev/null
exit 0
