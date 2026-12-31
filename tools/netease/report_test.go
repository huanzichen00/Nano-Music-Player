package main

import (
	"net/url"
	"reflect"
	"runtime"
	"testing"

	"github.com/go-musicfox/netease-music/util"
)

func TestReport(t *testing.T) {
	s := session{uid: 7}
	for _, phase := range []string{"start", "playend", "ui", "interrupt", "exception"} {
		r := request{UID: 7, ID: 23, Phase: phase, Seconds: 19, Version: "0.1.3", StartedMS: 10000, EventMS: 29000, DurationMS: 70000, BitrateKbps: 128}
		want := playbackLog{"play", map[string]any{"mainSite": "2", "mainSiteWeb": "2", "type": "song", "id": int64(23), "content": "", "end": phase, "time": int64(19), "wifi": 0, "download": 0}}
		if phase == "start" {
			r.Seconds = 0
			want = playbackLog{"startPlay", map[string]any{"mainSite": "2", "mainSiteWeb": "2", "type": "song", "id": int64(23), "content": ""}}
		}
		if runtime.GOOS == "darwin" {
			want = playbackLog{"_plv", map[string]any{"id": "23", "file": 4, "download": 0, "type": "song", "bitrate": 128, "resource_time": int64(70), "source": "track", "sourceId": "23", "sourcetype": "track"}}
			if phase != "start" {
				want.Action = "_pld"
				want.Fields["end"], want.Fields["time"], want.Fields["realtime"] = phase, int64(19), int64(19)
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
		{200, `{"code":200,"cookie":"private","uid":123}`, reply{"reported": true, "code": int32(200)}},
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
