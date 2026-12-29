package main

import (
	"encoding/json"
	"net/http"
	"net/url"
	"time"

	"github.com/go-musicfox/netease-music/util"
)

const reportOrigin = "https://clientlogusf.music.163.com"
const reportPath = "/api/feedback/weblog"

type playbackLog struct {
	Action string         `json:"action"`
	Fields map[string]any `json:"json"`
}

func (s *session) report(r request, send func(playbackLog) bool) reply {
	if s.uid <= 0 || r.UID != s.uid {
		return failure("login")
	}
	if r.ID <= 0 || r.Seconds < 0 || (r.Phase == "start") != (r.Seconds == 0) {
		return failure("query")
	}
	// The desktop Web Player uses case-sensitive names and a smaller payload
	// than the legacy Musicfox ReportService. Keep local timestamps private.
	fields := map[string]any{
		"id": r.ID, "type": "song", "content": "",
		"mainSite": "2", "mainSiteWeb": "2",
	}
	entry := playbackLog{Fields: fields}
	switch r.Phase {
	case "start":
		entry.Action = "startPlay"
	case "playend", "ui", "interrupt", "exception":
		entry.Action = "play"
		fields["end"], fields["time"], fields["wifi"], fields["download"] = r.Phase, r.Seconds, 0, 0
	default:
		return failure("query")
	}
	if !send(entry) {
		return failure("api")
	}
	return reply{"reported": true}
}

func sendReport(entry playbackLog) bool {
	// The helper dispatches SDK calls serially. Keep the upload bounded.
	previous := util.HTTPClientTimeout
	util.HTTPClientTimeout = 2 * time.Second
	defer func() { util.HTTPClientTimeout = previous }()
	return postReport(reportOrigin, entry)
}

func postReport(host string, entry playbackLog) bool {
	logs, err := json.Marshal([]playbackLog{entry})
	if err != nil {
		return false
	}
	endpoint := host + reportPath
	if csrf := util.GetCsrfToken(util.GetGlobalCookieJar()); csrf != "" {
		endpoint += "?csrf_token=" + url.QueryEscape(csrf)
	}
	// Ua alone selects a desktop user agent but leaves the SDK's OS at iOS.
	// Scope the override to this request so login and playback are unaffected.
	code, body, _ := util.CreateRequest("POST", endpoint, map[string]string{"logs": string(logs)}, &util.Options{
		Crypto: "weapi", Ua: "pc", Url: reportPath,
		Cookies: []*http.Cookie{{Name: "os", Value: "pc"}},
		Headers: map[string]string{"Origin": "https://music.163.com"},
	})
	return reportAccepted(code, body)
}

func reportAccepted(code float64, body []byte) bool {
	// CreateRequest defaults to 200 when it cannot parse the response code.
	var result struct{ Code int }
	return decode(code, body, &result) && result.Code == 200
}
