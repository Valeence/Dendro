package main

import (
	"bufio"
	"bytes"
	"crypto/ecdh"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/netip"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"golang.zx2c4.com/wireguard/conn"
	"golang.zx2c4.com/wireguard/device"
	"golang.zx2c4.com/wireguard/tun/netstack"
)

// Both ends on this computer only, so that no firewall asks anything.
type localBind struct {
	conn.Bind
	udp atomic.Pointer[net.UDPConn]
}

func newLocalBind() conn.Bind {
	return &localBind{Bind: conn.NewDefaultBind()}
}

func (l *localBind) BatchSize() int { return 1 }

func (l *localBind) Open(port uint16) ([]conn.ReceiveFunc, uint16, error) {
	udp, err := net.ListenUDP("udp4", &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1), Port: int(port)})
	if err != nil {
		return nil, 0, err
	}
	l.udp.Store(udp)
	receive := func(packets [][]byte, sizes []int, from []conn.Endpoint) (int, error) {
		size, address, err := udp.ReadFromUDPAddrPort(packets[0])
		if err != nil {
			return 0, err
		}
		sizes[0] = size
		from[0], err = l.ParseEndpoint(address.String())
		return 1, err
	}
	return []conn.ReceiveFunc{receive}, uint16(udp.LocalAddr().(*net.UDPAddr).Port), nil
}

func (l *localBind) Close() error {
	if udp := l.udp.Swap(nil); udp != nil {
		return udp.Close()
	}
	return nil
}

func (l *localBind) Send(packets [][]byte, to conn.Endpoint) error {
	udp := l.udp.Load()
	if udp == nil {
		return net.ErrClosed
	}
	for _, packet := range packets {
		address, err := netip.ParseAddrPort(to.DstToString())
		if err != nil || !address.Addr().IsLoopback() {
			return errors.New("not local")
		}
		if _, err = udp.WriteToUDPAddrPort(packet, address); err != nil {
			return err
		}
	}
	return nil
}

func pair(t *testing.T) (string, string) {
	private, err := ecdh.X25519().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	text := base64.StdEncoding.EncodeToString
	return text(private.Bytes()), text(private.PublicKey().Bytes())
}

func TestAddresses(t *testing.T) {
	r := request{Address: "10.10.0.2", Target: "10.10.0.1", Port: 22}
	if _, _, ok := r.addresses(); !ok {
		t.Fatal("IPv4")
	}
	for _, ip := range []string{"127.0.0.1", "1.1.1.1", "169.254.1.1", "::", "fd00::1", "10.10.0.2",
		"::ffff:10.10.0.1", "10.10.0.1\nallowed_ip=1.1.1.1/32"} {
		r.Target = ip
		if _, _, ok := r.addresses(); ok {
			t.Fatal(ip)
		}
	}
	r = request{Address: "fd00::2", Target: "fd00::1", Port: 22}
	if _, _, ok := r.addresses(); !ok {
		t.Fatal("IPv6")
	}
}

func TestRefusals(t *testing.T) {
	private, _ := pair(t)
	_, peer := pair(t)
	good := request{Endpoint: "127.0.0.1:0", Peer: peer, Address: "10.10.0.2", Target: "10.10.0.1", Port: 22, Key: private}
	for name, expected := range map[string]string{
		"endpoint": "endpoint", "key": "config", "psk": "config", "target": "config", "line": "request",
	} {
		r := good
		switch name {
		case "key":
			r.Key = "short"
		case "psk":
			r.Psk = "short"
		case "target":
			r.Target = "1.1.1.1"
		}
		line, _ := json.Marshal(r)
		if name == "line" {
			line = []byte("{")
		}
		var out bytes.Buffer
		serve(bytes.NewReader(append(line, '\n')), &out)
		if out.String() != fmt.Sprintf("{\"error\":%q}\n", expected) {
			t.Fatal(name, out.String())
		}
	}
}

// Closed pipes are the only sign that the module has left. The Mac then has to receive the last
// bytes and the end, or it would keep the terminals open. A Mac that is gone must not hold anyone.
func TestTheEndReachesTheMac(t *testing.T) {
	newBind = newLocalBind
	for _, gone := range []bool{false, true} {
		macKey, macPeer := pair(t)
		pcKey, pcPeer := pair(t)
		tun, stack, err := netstack.CreateNetTUN([]netip.Addr{netip.MustParseAddr("10.10.0.1")}, nil, 1280)
		if err != nil {
			t.Fatal(err)
		}
		bind := newLocalBind().(*localBind)
		mac := device.NewDevice(tun, bind, device.NewLogger(device.LogLevelSilent, ""))
		private, _ := key(macKey)
		peer, _ := key(pcPeer)
		settings := fmt.Sprintf("private_key=%s\npublic_key=%s\nallowed_ip=10.10.0.2/32\n", private, peer)
		if err = errors.Join(mac.IpcSet(settings), mac.Up()); err != nil {
			t.Fatal(err)
		}
		listener, err := stack.ListenTCPAddrPort(netip.MustParseAddrPort("10.10.0.1:22"))
		if err != nil {
			t.Fatal(err)
		}
		ended := make(chan string, 1)
		go func() {
			visitor, err := listener.Accept()
			if err != nil {
				return
			}
			_, _ = io.WriteString(visitor, "ready\n")
			said, err := io.ReadAll(visitor)
			ended <- fmt.Sprint(string(said), " ", err)
			_ = visitor.Close()
		}()

		in, write := io.Pipe()
		read, out := io.Pipe()
		left := make(chan struct{})
		go func() { serve(in, out); close(left) }()
		line, _ := json.Marshal(request{Endpoint: bind.udp.Load().LocalAddr().String(), Peer: macPeer,
			Address: "10.10.0.2", Target: "10.10.0.1", Port: 22, Key: pcKey})
		go func() { _, _ = write.Write(append(line, '\n')) }()
		lines := bufio.NewReader(read)
		for _, expected := range []string{"{}\n", "ready\n"} {
			if said, _ := lines.ReadString('\n'); said != expected {
				t.Fatal(said)
			}
		}
		if gone {
			mac.Close()
		}
		_, _ = io.WriteString(write, "last words")
		_ = write.Close()
		_ = read.Close()
		select {
		case <-left:
		case <-time.After(goodbye + time.Second):
			t.Fatal("the helper stays")
		}
		if gone {
			continue
		}
		select {
		case said := <-ended:
			if !strings.HasPrefix(said, "last words <nil>") {
				t.Fatal(said)
			}
		case <-time.After(time.Second):
			t.Fatal("the Mac still waits")
		}
		mac.Close()
	}
}
