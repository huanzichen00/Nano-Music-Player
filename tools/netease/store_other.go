//go:build !darwin || !cgo

package main

// No plaintext fallback when the native credential store is unavailable.
func systemStore() credentialStore { return nil }
