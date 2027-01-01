package main

import (
	"fmt"
	"io"
	"net/http"
	"net/http/cookiejar"
	"net/url"
	"strings"
	"testing"

	"github.com/go-musicfox/netease-music/util"
)

type logTransport func(*http.Request) (*http.Response, error)

func (f logTransport) RoundTrip(r *http.Request) (*http.Response, error) { return f(r) }

func TestDesktopReportTransport(t *testing.T) {
	old := util.GetGlobalCookieJar()
	defer util.SetGlobalCookieJar(old)
	jar, _ := cookiejar.New(nil)
	util.SetGlobalCookieJar(jar)
	r := request{ID: 23, Phase: "start", StartedMS: 1000, EventMS: 1000, Version: "0.1.3"}
	entry, _ := r.reportEvent()
	if r.uploadLog(entry, logTransport(func(req *http.Request) (*http.Response, error) { t.Fatal("sent guest session"); return nil, nil }))["report_failure"] != "session" {
		t.Fatal("missing session")
	}
	target, _ := url.Parse(reportOrigin)
	jar.SetCookies(target, []*http.Cookie{{Name: "MUSIC_U", Value: "fixture"}, {Name: "other", Value: "unrelated"}})
	for _, tc := range []struct {
		status  int
		body    string
		failure string
	}{
		{200, `{"code":200,"data":{"successfiles":["%s"]}}`, ""},
		{200, `{"code":200}`, "receipt"},
		{200, `{"code":200,"data":{"successfiles":["old"]}}`, "receipt"},
		{200, `{"code":401,"message":"private"}`, "service"},
		{200, "bad", "response"},
		{307, "", "service"},
		{503, "", "service"},
	} {
		calls := 0
		result := r.uploadLog(entry, logTransport(func(req *http.Request) (*http.Response, error) {
			calls++
			if req.URL.String() != "https://clientlog3.music.163.com/api/clientlog/encrypt/upload?multiupload=true" || req.Method != "POST" || req.Header.Get("Cookie") != "MUSIC_U=fixture" {
				t.Fatal("invalid recipient or cookies")
			}
			reader, err := req.MultipartReader()
			if err != nil {
				t.Fatal(err)
			}
			part, err := reader.NextPart()
			if err != nil || part.FormName() != "file" || !strings.HasPrefix(part.FileName(), "op_") {
				t.Fatal("missing file")
			}
			buf, err := io.ReadAll(part)
			if err != nil || !strings.HasPrefix(string(buf), "NCBL") || strings.Contains(string(buf), "fixture") {
				t.Fatal("bad packet")
			}
			if _, err = reader.NextPart(); err != io.EOF {
				t.Fatal("multiple events")
			}
			body := strings.ReplaceAll(tc.body, "%s", part.FileName())
			return &http.Response{StatusCode: tc.status, Header: http.Header{"Location": {"https://example.org/"}}, Body: io.NopCloser(strings.NewReader(body)), Request: req}, nil
		}))
		if (tc.failure == "" || tc.failure == "receipt") && result["code"] != int32(200) {
			t.Fatal("missing service code", result)
		}
		if calls != 1 || (tc.failure == "" && result["reported"] != true) || (tc.failure != "" && result["report_failure"] != tc.failure) || strings.Contains(fmt.Sprint(result), "private") {
			t.Fatal(tc, result, calls)
		}
	}
}

func TestDesktopReportSources(t *testing.T) {
	for _, source := range []string{"list", "album"} {
		r := request{ID: 12, Source: source, SourceID: 42, StartedMS: 1, EventMS: 1, Version: "0.1.3"}
		for _, phase := range []string{"start", "playend"} {
			r.Phase = phase
			event, ok := r.reportEvent()
			if !ok || event.Fields["source"] != source || event.Fields["sourceId"] != "42" {
				t.Fatal(event)
			}
		}
	}
	for _, r := range []request{{Source: "list"}, {Source: "album", SourceID: -1}, {Source: "userfm", SourceID: 3}, {Source: "unknown"}} {
		r.StartedMS, r.EventMS, r.Version, r.Phase = 1, 1, "0.1.3", "start"
		if _, ok := r.reportEvent(); ok {
			t.Fatal("invalid source")
		}
	}
}
