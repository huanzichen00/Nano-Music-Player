package main

import (
	"encoding/json"
	"io"
	"net/http"
	"net/url"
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

// Run the same account, playback and lyrics SDK calls as the desktop
// helper, intercepting every HTTP request before it leaves this process.
type playbackFixtureTransport struct{ paths []string }

func (f *playbackFixtureTransport) RoundTrip(req *http.Request) (*http.Response, error) {
	f.paths = append(f.paths, req.URL.Path)
	body := `{"code":200,"profile":{"userId":23,"nickname":"Test"}}`
	if strings.Contains(req.URL.Path, "lyric") {
		body = `{"code":200,"lrc":{"lyric":"[00:00]test"}}`
	} else if strings.Contains(req.URL.Path, "player/url") {
		body = `{"code":200,"data":[{"id":123,"code":200,"url":"https://example.invalid/test","br":128000}]}`
	}
	return &http.Response{StatusCode: 200, Header: make(http.Header), Body: io.NopCloser(strings.NewReader(body)), Request: req}, nil
}

func TestReportSessionAfterMediaRequests(t *testing.T) {
	oldJar, oldTransport := util.GetGlobalCookieJar(), http.DefaultTransport
	defer func() { util.SetGlobalCookieJar(oldJar); http.DefaultTransport = oldTransport }()
	fixture := &playbackFixtureTransport{}
	http.DefaultTransport = fixture
	s := session{store: &memoryStore{data: []byte(`{"MUSIC_U":"synthetic","__csrf":"fixture"}`)}}
	endpoint, err := url.Parse(reportOrigin + reportPath)
	if err != nil {
		t.Fatal(err)
	}
	for _, op := range []string{"restore", "url", "lyrics"} {
		result := s.execute(request{Op: op, ID: 123})
		if result["error"] != nil || s.uid != 23 {
			t.Fatal(op, result["error"])
		}
		jar := util.GetGlobalCookieJar()
		if util.CookieValueByName(jar.Cookies(endpoint), "MUSIC_U", "") != "synthetic" {
			t.Fatalf("lost upload login after %s, main host logged in=%v, calls=%v", op, util.CookieValueByName(jar.Cookies(origin), "MUSIC_U", "") == "synthetic", fixture.paths)
		}
	}
	s.reset()
	if util.CookieValueByName(util.GetGlobalCookieJar().Cookies(endpoint), "MUSIC_U", "") != "" {
		t.Fatal("session survived logout")
	}
}

func TestSessionJarHonorsServerScopeAndDeletion(t *testing.T) {
	old := util.GetGlobalCookieJar()
	defer util.SetGlobalCookieJar(old)
	s := session{}
	s.reset()
	jar := util.GetGlobalCookieJar()
	target, _ := url.Parse(reportOrigin + reportPath)
	apply := func(header string) {
		resp := http.Response{Header: http.Header{"Set-Cookie": {header}}}
		jar.SetCookies(origin, resp.Cookies())
	}
	token := func(u *url.URL) string { return util.CookieValueByName(jar.Cookies(u), "MUSIC_U", "") }
	apply("MUSIC_U=test; Domain=music.163.com; Secure; Path=/")
	if token(target) != "test" {
		t.Fatal("missing shared session")
	}
	apply("MUSIC_U=test; Secure; Path=/")
	if token(target) != "" || token(origin) != "test" {
		t.Fatal("ignored host restriction")
	}
	apply("MUSIC_U=next; Domain=music.163.com; Secure; Path=/")
	if token(target) != "next" {
		t.Fatal("ignored refresh")
	}
	apply("MUSIC_U=; Domain=music.163.com; Path=/; Max-Age=0")
	if token(origin) != "" || token(target) != "" {
		t.Fatal("ignored deletion")
	}
}
