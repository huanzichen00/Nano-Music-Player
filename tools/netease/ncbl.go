package main

import (
	"crypto/rand"
	"encoding/binary"
	"errors"
	"io"
	"math/big"

	"github.com/klauspost/compress/zstd"
	"golang.org/x/crypto/chacha20"
)

// NetEase client log v3 wire format. One short playback event per HTTPS
// request. Never split a record across frames or persist the encoded body.
// Interop references and fixture provenance: docs/NETEASE_PLAYBACK_HISTORY.md.
func encodeLog(meta, record []byte) ([]byte, error) {
	if len(record) == 0 || len(record) > 32768 {
		return nil, errors.New("invalid playback record length")
	}
	enc, err := zstd.NewWriter(nil, zstd.WithEncoderConcurrency(1), zstd.WithEncoderCRC(false))
	if err != nil {
		return nil, err
	}
	defer enc.Close()
	return logFrame(meta, enc.EncodeAll(record, nil), rand.Reader)
}

func logFrame(meta, compressed []byte, entropy io.Reader) ([]byte, error) {
	const fixed = 74
	header := fixed + len(meta)
	if header > 65535 || len(compressed) == 0 || len(compressed) > 32768 {
		return nil, errors.New("invalid client log frame length")
	}
	// NetEase's public upload key and fixed-width representation are part
	// of this protocol. Authentication and transport security rely on TLS.
	modulus, _ := new(big.Int).SetString("fd90bd466ff9bc8a3fec2fbcf263b90d5c564879fa5d7aab89b31c1d5cb4139d", 16)
	secret, err := rand.Int(entropy, modulus)
	if err != nil {
		return nil, err
	}
	key := secret.FillBytes(make([]byte, 32))
	packet := make([]byte, header+6+len(compressed))
	copy(packet, "NCBL")
	le := binary.LittleEndian
	le.PutUint32(packet[4:], 3)
	le.PutUint16(packet[8:], uint16(header))
	id := packet[10:26]
	if _, err = io.ReadFull(entropy, id); err != nil {
		return nil, err
	}
	id[6] = id[6]&15 | 0x40
	id[8] = id[8]&63 | 0x80
	wrapped := packet[26:58]
	new(big.Int).Exp(secret, big.NewInt(65537), modulus).FillBytes(wrapped)
	if _, err = io.ReadFull(entropy, packet[58:60]); err != nil {
		return nil, err
	}
	copy(packet[62:66], packet[58:62])
	le.PutUint32(packet[66:], uint32(6+len(compressed)))
	le.PutUint16(packet[70:], 0x4343)
	le.PutUint16(packet[72:], uint16(len(meta)))
	le.PutUint16(packet[header:], uint16(len(compressed)))
	copy(packet[header+2:header+6], packet[58:62])
	write := func(dst, src, k []byte) error {
		stream, err := chacha20.NewUnauthenticatedCipher(k, id[:12])
		if err != nil {
			return err
		}
		stream.SetCounter(le.Uint32(id[12:]) >> 2)
		stream.XORKeyStream(dst, src)
		return nil
	}
	if err = write(packet[fixed:header], meta, wrapped); err != nil {
		return nil, err
	}
	if err = write(packet[header+6:], compressed, key); err != nil {
		return nil, err
	}
	return packet, nil
}
