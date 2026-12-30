package main

import (
	"encoding/json"
	"net/http/cookiejar"
	"net/url"
	"strconv"
	"time"

	"github.com/go-musicfox/netease-music/util"
)

const reportPath = "/api/feedback/weblog"

type playbackLog struct {
	Action string         `json:"action"`
	Fields map[string]any `json:"json"`
}

func (s *session) report(r request, send func(playbackLog) reply) reply {
	if s.uid <= 0 || r.UID != s.uid {
		return failure("login")
	}
	if r.ID <= 0 || r.Seconds < 0 || (r.Phase == "start") != (r.Seconds == 0) {
		return reply{"report_failure": "invalid"}
	}
	entry, ok := reportEvent(r, nativeReports)
	if !ok {
		return reply{"report_failure": "invalid"}
	}
	return send(entry)
}

func reportEvent(r request, native bool) (playbackLog, bool) {
	fields := map[string]any{"id": r.ID, "type": "song", "content": ""}
	entry := playbackLog{Action: "startPlay", Fields: fields}
	if native {
		entry.Action = "startplay"
		fields["mainsite"], fields["mainsiteWeb"] = "1", "1"
		switch r.Source {
		case "list", "album":
			if r.SourceID <= 0 {
				return playbackLog{}, false
			}
			id := strconv.FormatInt(r.SourceID, 10)
			fields["content"] = "id=" + id
			if r.Phase != "start" {
				fields["sourceId"] = id
			}
		case "dailySongRecommend", "userfm", "":
			if r.SourceID != 0 {
				return playbackLog{}, false
			}
		default:
			return playbackLog{}, false
		}
		if r.Phase != "start" && r.Source != "" {
			fields["source"] = r.Source
		}
	} else {
		fields["mainSite"], fields["mainSiteWeb"] = "2", "2"
	}
	switch r.Phase {
	case "start":
		return entry, true
	case "playend", "ui", "interrupt", "exception":
		entry.Action = "play"
		fields["end"], fields["time"], fields["wifi"], fields["download"] = r.Phase, r.Seconds, 0, 0
	default:
		return playbackLog{}, false
	}
	return entry, true
}

func (r request) sendReport(entry playbackLog) reply {
	// The helper dispatches SDK calls serially. Keep the upload bounded.
	previous := util.HTTPClientTimeout
	util.HTTPClientTimeout = 2 * time.Second
	defer func() { util.HTTPClientTimeout = previous }()
	return postReport(reportOrigin, entry, r.Version)
}

func postReport(host string, entry playbackLog, version string) reply {
	logs, err := json.Marshal([]playbackLog{entry})
	if err != nil {
		return reply{"report_failure": "invalid"}
	}
	endpoint := host + reportPath
	options := reportOptions(version)
	if options.Crypto == "weapi" {
		if csrf := util.GetCsrfToken(util.GetGlobalCookieJar()); csrf != "" {
			endpoint += "?csrf_token=" + url.QueryEscape(csrf)
		}
	} else {
		// The EAPI transport writes its profile into the shared jar at /.
		// Only copy cookies already scoped to the upload host. The helper
		// dispatches requests synchronously, so restore before the next one.
		target, err := url.Parse(endpoint)
		if err != nil || version == "" {
			return reply{"report_failure": "invalid"}
		}
		sessionJar := util.GetGlobalCookieJar()
		uploadJar, _ := cookiejar.New(nil)
		cookies := sessionJar.Cookies(target)
		if util.CookieValueByName(cookies, "MUSIC_U", "") == "" {
			return reply{"report_failure": "session"}
		}
		for _, cookie := range cookies {
			cookie.Path = "/"
		}
		uploadJar.SetCookies(target, cookies)
		util.SetGlobalCookieJar(uploadJar)
		defer util.SetGlobalCookieJar(sessionJar)
	}
	code, body, _ := util.CreateRequest("POST", endpoint, map[string]string{"logs": string(logs)}, options)
	return reportResponse(code, body)
}

func reportResponse(code float64, body []byte) reply {
	// The SDK uses 520 for transport errors and can default to 200 on
	// malformed responses. Never forward raw messages, URLs or cookies.
	var result struct{ Code *int32 }
	if json.Unmarshal(body, &result) != nil || result.Code == nil {
		if code == 520 {
			return reply{"report_failure": "transport"}
		}
		return reply{"report_failure": "response"}
	}
	if code != 200 || *result.Code != 200 {
		return reply{"report_failure": "service", "code": *result.Code}
	}
	return reply{"reported": true}
}
