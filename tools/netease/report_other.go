//go:build !darwin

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

func (r request) reportEvent() (playbackLog, bool) {
	fields := map[string]any{"id": r.ID, "type": "song", "content": "", "mainSite": "2", "mainSiteWeb": "2"}
	switch r.Phase {
	case "start":
		return playbackLog{"startPlay", fields}, true
	case "playend", "ui", "interrupt", "exception":
		fields["end"], fields["time"], fields["wifi"], fields["download"] = r.Phase, r.Seconds, 0, 0
		return playbackLog{"play", fields}, true
	}
	return playbackLog{}, false
}

func (r request) sendReport(entry playbackLog) reply {
	logs, err := json.Marshal([]playbackLog{entry})
	if err != nil {
		return reply{"report_failure": "invalid"}
	}
	previous := util.HTTPClientTimeout
	util.HTTPClientTimeout = 2 * time.Second
	defer func() { util.HTTPClientTimeout = previous }()
	endpoint := reportOrigin + reportPath
	if csrf := util.GetCsrfToken(util.GetGlobalCookieJar()); csrf != "" {
		endpoint += "?csrf_token=" + url.QueryEscape(csrf)
	}
	code, body, _ := util.CreateRequest("POST", endpoint, map[string]string{"logs": string(logs)}, &util.Options{
		Crypto: "weapi", Ua: "pc", Url: reportPath,
		Cookies: []*http.Cookie{{Name: "os", Value: "pc"}},
		Headers: map[string]string{"Origin": "https://music.163.com"},
	})
	return reportResponse(code, body)
}
