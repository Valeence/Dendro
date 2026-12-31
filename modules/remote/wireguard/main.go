// DendroWireGuard goes through the WireGuard of the user to one Mac, for one connection. It speaks
// on its standard input and output only: no network card, no route, no DNS and no rights are asked
// of Windows, and the rest of the PC does not go through the tunnel.
package main

import (
	"bufio"
	"context"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/netip"
	"os"
	"strconv"
	"strings"
	"time"

	"golang.zx2c4.com/wireguard/conn"
	"golang.zx2c4.com/wireguard/device"
	"golang.zx2c4.com/wireguard/tun/netstack"
)

const (
	opening = 12 * time.Second
	// Left to the Mac to close its side. When it is gone, it never answers.
	goodbye = 1500 * time.Millisecond
)

// The first line of the input. What follows goes to the Mac.
type request struct {
	Endpoint string
	Peer     string
	Address  string
	Target   string
	Port     uint16
	Key      string
	Psk      string
}

// The first line of the output. What follows comes from the Mac.
type reply struct {
	Error string `json:"error,omitempty"`
}

type stream interface {
	net.Conn
	CloseWrite() error
}

// The tests stay on this computer.
var newBind = conn.NewDefaultBind

// Keys are written in base 64 in the files of WireGuard, and in base 16 in its settings.
func key(text string) (string, bool) {
	bytes, err := base64.StdEncoding.DecodeString(text)
	defer clear(bytes)
	return fmt.Sprintf("%x", bytes), err == nil && len(bytes) == 32
}

func (r request) addresses() (netip.Addr, netip.AddrPort, bool) {
	private := func(ip netip.Addr) bool {
		shared := netip.MustParsePrefix("100.64.0.0/10")
		return ip.Zone() == "" && !ip.Is4In6() && (ip.IsPrivate() || shared.Contains(ip))
	}
	local, _ := netip.ParseAddr(r.Address)
	target, _ := netip.ParseAddr(r.Target)
	valid := r.Port != 0 && private(local) && private(target) && local != target && local.BitLen() == target.BitLen()
	return local, netip.AddrPortFrom(target, r.Port), valid
}

func resolve(ctx context.Context, endpoint string) (netip.AddrPort, bool) {
	host, port, err := net.SplitHostPort(endpoint)
	if err != nil || host == "" || len(host) > 253 || strings.ContainsAny(host, " \t\r\n%/\\") {
		return netip.AddrPort{}, false
	}
	number, err := strconv.ParseUint(port, 10, 16)
	if err != nil || number == 0 {
		return netip.AddrPort{}, false
	}
	ips, _ := net.DefaultResolver.LookupNetIP(ctx, "ip", host)
	for _, ip := range ips {
		ip = ip.Unmap()
		if ip.IsGlobalUnicast() || ip.IsLoopback() {
			return netip.AddrPortFrom(ip, uint16(number)), true
		}
	}
	return netip.AddrPort{}, false
}

func dial(ctx context.Context, r request) (stream, func(), string) {
	local, target, ok := r.addresses()
	private, isKey := key(r.Key)
	peer, isPeer := key(r.Peer)
	if !ok || !isKey || !isPeer {
		return nil, nil, "config"
	}
	psk := ""
	if r.Psk != "" {
		shared, isPsk := key(r.Psk)
		if !isPsk {
			return nil, nil, "config"
		}
		psk = "preshared_key=" + shared + "\n"
	}
	endpoint, ok := resolve(ctx, r.Endpoint)
	if !ok {
		return nil, nil, "endpoint"
	}
	tun, stack, err := netstack.CreateNetTUN([]netip.Addr{local}, nil, 1280)
	if err != nil {
		return nil, nil, "wireguard"
	}
	tunnel := device.NewDevice(tun, newBind(), device.NewLogger(device.LogLevelSilent, ""))
	// Only the Mac can be reached, even when this WireGuard leads to more.
	only := netip.PrefixFrom(target.Addr(), target.Addr().BitLen())
	settings := fmt.Sprintf("private_key=%s\npublic_key=%s\n%sendpoint=%s\nallowed_ip=%s\npersistent_keepalive_interval=25\n",
		private, peer, psk, endpoint, only)
	if tunnel.IpcSet(settings) != nil || tunnel.Up() != nil {
		tunnel.Close()
		return nil, nil, "wireguard"
	}
	mac, err := stack.DialContextTCPAddrPort(ctx, target)
	if err != nil {
		tunnel.Close()
		return nil, nil, "unreachable"
	}
	return mac, func() { mac.Close(); tunnel.Close() }, ""
}

func serve(in io.Reader, out io.Writer) {
	input := bufio.NewReader(in)
	output := json.NewEncoder(out)
	line, err := input.ReadSlice('\n')
	var r request
	if err != nil || json.Unmarshal(line, &r) != nil {
		_ = output.Encode(reply{Error: "request"})
		return
	}
	clear(line)
	ctx, cancel := context.WithTimeout(context.Background(), opening)
	defer cancel()
	mac, end, problem := dial(ctx, r)
	if problem != "" {
		_ = output.Encode(reply{Error: problem})
		return
	}
	defer end()
	if output.Encode(reply{}) != nil {
		return
	}
	// The module closes both when it disconnects, and Windows when the module is gone.
	done := make(chan struct{}, 2)
	go func() { _, _ = io.Copy(mac, input); done <- struct{}{} }()
	go func() { _, _ = io.Copy(out, mac); done <- struct{}{} }()
	<-done
	// The Mac ends its terminals once it sees the end. Closing the tunnel at once would lose it.
	_ = mac.CloseWrite()
	_ = mac.SetReadDeadline(time.Now().Add(goodbye))
	_, _ = io.Copy(io.Discard, mac)
}

func main() {
	serve(os.Stdin, os.Stdout)
}
