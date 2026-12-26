package main

import (
	"encoding/json"
	"net/http"
	"strings"
	"testing"

	"github.com/go-musicfox/netease-music/service"
	"github.com/go-musicfox/netease-music/util"
)

type memoryStore struct {
	data   []byte
	denied bool
}

func (m *memoryStore) read() ([]byte, bool) { return m.data, !m.denied }
func (m *memoryStore) write(data []byte) bool {
	if m.denied {
		return false
	}
	m.data = data
	return true
}
func (m *memoryStore) remove() bool { return m.write(nil) }

func TestPrivateSession(t *testing.T) {
	store := &memoryStore{}
	s := session{store: store}
	s.reset()
	defer s.reset()
	info := func() (float64, []byte) {
		if util.CookieValueByName(util.GetGlobalCookieJar().Cookies(origin), "MUSIC_U", "") != "private" {
			t.Fatal("no login cookie")
		}
		return 200, []byte(`{"profile":{"userId":23,"nickname":"User"}}`)
	}
	if s.restore(info)["status"] != 0 {
		t.Fatal("first run")
	}
	util.GetGlobalCookieJar().SetCookies(origin, []*http.Cookie{{Name: "MUSIC_U", Value: "private"}, {Name: "other", Value: "unrelated"}})
	result := s.account(false, info)
	encoded, _ := json.Marshal(result)
	if result["uid"] != s.uid || result["remembered"] != true || strings.Contains(string(encoded), "private") || strings.Contains(string(store.data), "unrelated") {
		t.Fatal("session isolation")
	}
	s.reset()
	if restored := s.restore(info); restored["uid"] != s.uid || restored["user"] != "User" || s.uid != 23 {
		t.Fatal("restore")
	}
	store.denied = true
	if s.execute(request{Op: "logout"})["error"] != "forget" || s.uid != 23 {
		t.Fatal("denied sign out")
	}
	store.denied = false
	if s.execute(request{Op: "logout"})["status"] != 0 || s.uid != 0 || store.data != nil || util.CookieValueByName(util.GetGlobalCookieJar().Cookies(origin), "MUSIC_U", "") != "" {
		t.Fatal("sign out")
	}
}
func TestRestoreFailure(t *testing.T) {
	m := &memoryStore{data: []byte(`{"MUSIC_U":"test"}`)}
	s := session{store: m}
	defer s.reset()
	if s.restore(func() (float64, []byte) { return 503, nil })["error"] != "api" || m.data == nil || s.uid != 0 {
		t.Fatal("outage")
	}
	if s.restore(func() (float64, []byte) { return 301, nil })["error"] != "login" || m.data != nil {
		t.Fatal("expired")
	}
}

func TestQRChallengeEndsAttempt(t *testing.T) {
	s := session{login: &service.LoginQRService{}}
	if s.qrStatus(801, nil)["status"] != 801 || s.login == nil {
		t.Fatal("pending")
	}
	if s.qrStatus(-462, nil)["error"] != "verification" || s.login != nil || s.uid != 0 {
		t.Fatal("challenge")
	}
	if s.execute(request{Op: "check"})["error"] != "expired" {
		t.Fatal("should require a new QR code")
	}
}
