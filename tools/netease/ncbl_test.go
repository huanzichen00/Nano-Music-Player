package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"testing"
)

// Compare outbound bytes to the public MeiloX NcblCodecTest fixture.
// Supply the fixture's single raw Zstandard block to avoid encoder variance.
func TestLogFrameInterop(t *testing.T) {
	meta := []byte(`{"app":"MeiloX","device":{"model":"Pixel 10 Pro","locale":"zh-Hans-HK","label":"听歌 🎧 東京"}}`)
	record := []byte("1790300000\x01play\x01" + `{"id":"123456","time":7,"source":"list"}`)
	compressed := append([]byte{0x28, 0xb5, 0x2f, 0xfd, 0x20, byte(len(record)), 0xc1, 1, 0}, record...)
	entropy, _ := hex.DecodeString("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f00112233445546778899aabbccddeeff4523")
	frame, err := logFrame(meta, compressed, bytes.NewReader(entropy))
	if err != nil {
		t.Fatal(err)
	}
	if fmt.Sprintf("%x", sha256.Sum256(frame)) != "afbc3867552e4fe865fbd994cfe330bf23b9180c887c9d0485937935bad48c1c" {
		t.Fatalf("incompatible frame, sizes %d %d %d", len(meta), len(record), len(frame))
	}
}

func TestLogBoundsAndFreshness(t *testing.T) {
	for _, length := range []int{0, 32769} {
		if _, err := encodeLog(nil, make([]byte, length)); err == nil {
			t.Fatal(length)
		}
	}
	if _, err := logFrame(make([]byte, 65536), []byte("play"), nil); err == nil {
		t.Fatal("metadata overflow")
	}
	if _, err := logFrame(nil, []byte("play"), bytes.NewReader(nil)); err == nil {
		t.Fatal("entropy failure")
	}
	a, err := encodeLog([]byte("{}"), []byte("fixture"))
	if err != nil {
		t.Fatal(err)
	}
	b, err := encodeLog([]byte("{}"), []byte("fixture"))
	if err != nil || bytes.Equal(a[10:58], b[10:58]) || len(b) != 76+int(binary.LittleEndian.Uint32(b[66:])) {
		t.Fatal("bad frame")
	}
}
