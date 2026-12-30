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
		if nativeReports {
			delete(want.Fields, "mainSite")
			delete(want.Fields, "mainSiteWeb")
			want.Fields["mainsite"], want.Fields["mainsiteWeb"] = "1", "1"
			if phase == "start" {
				want.Action = "startplay"
			}
		}
		calls := 0
		got := s.report(r, func(v playbackLog) reply { calls++; return reply{"reported": reflect.DeepEqual(v, want)} })
		if calls != 1 || got["reported"] != true {
			t.Fatal(phase, got, calls)
		}
		if s.report(r, func(playbackLog) reply { return reply{"report_failure": "transport"} })["report_failure"] != "transport" {
			t.Fatal("lost failure")
		}
	}
	for _, bad := range []request{
		{UID: 8, ID: 23, Phase: "start"}, {UID: 7, ID: 23, Phase: "ui"}, {UID: 7, Phase: "start"},
		{UID: 7, ID: 23, Phase: "start", Seconds: 3}, {UID: 7, ID: 23, Phase: "unknown", Seconds: 3},
		{UID: 7, ID: 23, Phase: "playend", Seconds: -1},
	} {
		if got := s.report(bad, func(playbackLog) reply { t.Fatal("invalid request sent"); return nil }); got["error"] != "login" && got["report_failure"] != "invalid" {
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
		if err != nil || r.Method != "POST" || r.FormValue("params") == "" {
			t.Error("missing report fields")
		} else if nativeReports {
			if os.Value != "osx" || r.Header.Get("os") != "osx" || r.Header.Get("appver") != "0.1.3" ||
				!strings.Contains(r.UserAgent(), "NanoMusicPlayer/0.1.3") || r.URL.Path != "/eapi/feedback/weblog" || r.URL.RawQuery != "" {
				t.Error("unexpected macOS report")
			}
			version, err := r.Cookie("osver")
			if err != nil || version.Value == "" || version.Value == "17.4.1" {
				t.Error("unexpected mobile OS default")
			}
		} else if os.Value != "pc" || r.Header.Get("os") != "pc" || r.URL.Path != "/weapi/feedback/weblog" || r.URL.Query().Get("csrf_token") != "fixture" {
			t.Error("unexpected web report")
		}
		if login, err := r.Cookie("MUSIC_U"); err != nil || login.Value != "test" {
			t.Error("session absent")
		}
		io.WriteString(w, `{"code":200,"data":"success"}`)
	}))
	defer server.Close()
	u, _ := url.Parse(server.URL)
	jar.SetCookies(u, []*http.Cookie{{Name: "MUSIC_U", Value: "test"}})
	if postReport(server.URL, playbackLog{Action: "startPlay", Fields: map[string]any{"id": 23}}, "0.1.3")["reported"] != true {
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
	for _, tc := range []struct {
		code float64
		body string
		want reply
	}{
		{200, `{"code":200}`, reply{"reported": true}},
		{200, `{}`, reply{"report_failure": "response"}},
		{200, "not json", reply{"report_failure": "response"}},
		{520, "https://host/private", reply{"report_failure": "transport"}},
		{520, `{"code":520}`, reply{"report_failure": "service", "code": int32(520)}},
		{200, `{"code":401,"message":"private"}`, reply{"report_failure": "service", "code": int32(401)}},
	} {
		if got := reportResponse(tc.code, []byte(tc.body)); !reflect.DeepEqual(got, tc.want) {
			t.Fatal(got)
		}
	}
}

func TestReportSources(t *testing.T) {
	for _, source := range []string{"list", "album"} {
		r := request{ID: 12, Phase: "start", Source: source, SourceID: 42}
		start, ok := reportEvent(r, true)
		if !ok || start.Action != "startplay" || start.Fields["content"] != "id=42" || start.Fields["source"] != nil {
			t.Fatal("start", start)
		}
		r.Phase = "playend"
		r.Seconds = 50
		end, ok := reportEvent(r, true)
		if !ok || end.Fields["source"] != source || end.Fields["sourceId"] != "42" || end.Fields["content"] != "id=42" {
			t.Fatal("end", end)
		}
		web, ok := reportEvent(r, false)
		if !ok || web.Fields["sourceId"] != nil || web.Fields["content"] != "" || web.Fields["mainSite"] != "2" {
			t.Fatal("web", web)
		}
	}
	for _, r := range []request{{Source: "list"}, {Source: "album", SourceID: -1}, {Source: "userfm", SourceID: 3}, {Source: "unknown"}} {
		if _, ok := reportEvent(r, true); ok {
			t.Fatal("invalid source")
		}
	}
}
