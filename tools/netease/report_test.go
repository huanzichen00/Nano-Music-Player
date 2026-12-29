package main

import (
	"io"
	"net/http"
	"net/http/cookiejar"
	"net/http/httptest"
	"net/url"
	"reflect"
	"strings"
	"testing"

	"github.com/go-musicfox/netease-music/util"
)

func TestReport(t *testing.T) {
	s := session{uid: 7}
	for _, phase := range []string{"start", "playend", "ui", "interrupt", "exception"} {
		r := request{UID: 7, ID: 23, Phase: phase, Seconds: 19}
		want := playbackLog{"play", map[string]any{"mainSite": "2", "mainSiteWeb": "2", "type": "song", "id": int64(23), "content": "", "end": phase, "time": int64(19), "wifi": 0, "download": 0}}
		if phase == "start" {
			r.Seconds = 0
			want = playbackLog{"startPlay", map[string]any{"mainSite": "2", "mainSiteWeb": "2", "type": "song", "id": int64(23), "content": ""}}
		}
		calls := 0
		got := s.report(r, func(v playbackLog) bool { calls++; return reflect.DeepEqual(v, want) })
		if calls != 1 || got["reported"] != true {
			t.Fatal(phase, got, calls)
		}
		if s.report(r, func(playbackLog) bool { return false })["error"] != "api" {
			t.Fatal("lost failure")
		}
	}
	for _, bad := range []request{
		{UID: 8, ID: 23, Phase: "start"}, {UID: 7, ID: 23, Phase: "ui"}, {UID: 7, Phase: "start"},
		{UID: 7, ID: 23, Phase: "start", Seconds: 3}, {UID: 7, ID: 23, Phase: "unknown", Seconds: 3},
		{UID: 7, ID: 23, Phase: "playend", Seconds: -1},
	} {
		if s.report(bad, func(playbackLog) bool { t.Fatal("invalid request sent"); return false })["error"] == nil {
			t.Fatal(bad)
		}
	}
	s.uid = 0
	if s.report(request{ID: 23, Phase: "start"}, nil)["error"] != "login" {
		t.Fatal("guest")
	}
}

func TestDesktopReportTransport(t *testing.T) {
	old := util.GetGlobalCookieJar()
	defer util.SetGlobalCookieJar(old)
	jar, _ := cookiejar.New(nil)
	util.SetGlobalCookieJar(jar)
	jar.SetCookies(origin, []*http.Cookie{{Name: "__csrf", Value: "fixture"}})
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		os, err := r.Cookie("os")
		if err != nil || os.Value != "pc" || r.Header.Get("os") != "pc" || !strings.Contains(r.UserAgent(), "Macintosh") {
			t.Error("inconsistent desktop profile")
		}
		if r.Method != "POST" || r.URL.Path != "/weapi/feedback/weblog" || r.URL.Query().Get("csrf_token") != "fixture" || r.FormValue("params") == "" {
			t.Error("unexpected report transport")
		}
		if login, err := r.Cookie("MUSIC_U"); err != nil || login.Value != "test" {
			t.Error("session absent")
		}
		io.WriteString(w, `{"code":200,"data":"success"}`)
	}))
	defer server.Close()
	u, _ := url.Parse(server.URL)
	jar.SetCookies(u, []*http.Cookie{{Name: "MUSIC_U", Value: "test"}})
	if !postReport(server.URL, playbackLog{Action: "startPlay", Fields: map[string]any{"id": 23}}) {
		t.Fatal("no response")
	}
	if util.CookieValueByName(jar.Cookies(u), "os", "") != "" {
		t.Fatal("profile persisted")
	}
}

// Login is restored on the main site, while uploads go to a subdomain.
// Check the actual upload URL without ever making a network request.
func TestRestoredSessionCoversReportHost(t *testing.T) {
	old := util.GetGlobalCookieJar()
	defer util.SetGlobalCookieJar(old)
	s := session{store: &memoryStore{data: []byte(`{"MUSIC_U":"fixture","__csrf":"token"}`)}}
	result := s.restore(func() (float64, []byte) {
		return 200, []byte(`{"profile":{"userId":23,"nickname":"User"}}`)
	})
	if result["status"] != 803 {
		t.Fatal("fixture login failed")
	}
	endpoint, err := url.Parse(reportOrigin + reportPath)
	if err != nil {
		t.Fatal(err)
	}
	jar := util.GetGlobalCookieJar()
	cookies := jar.Cookies(endpoint)
	if util.CookieValueByName(cookies, "MUSIC_U", "") != "fixture" ||
		util.CookieValueByName(cookies, "__csrf", "") != "token" ||
		util.GetCsrfToken(jar) != "token" {
		t.Fatal("report host lost the restored session")
	}
}

func TestReportRequiresBusinessSuccess(t *testing.T) {
	if !reportAccepted(200, []byte(`{"code":200}`)) {
		t.Fatal("missing success")
	}
	for _, body := range []string{"", "{}", "not json", `{"code":401}`} {
		if reportAccepted(200, []byte(body)) {
			t.Fatal(body)
		}
	}
}
