package main

import (
	"encoding/json"
	"strconv"
	"time"

	"github.com/go-musicfox/netease-music/util"
)

type playbackLog struct {
	Action string         `json:"action"`
	Fields map[string]any `json:"json"`
}

func (s *session) report(r request, send func(playbackLog) bool) reply {
	if s.uid <= 0 || r.UID != s.uid {
		return failure("login")
	}
	if r.ID <= 0 || r.Seconds < 0 || (r.Phase == "start") != (r.Seconds == 0) || r.StartedMS <= 0 || r.EventMS <= 0 {
		return failure("query")
	}
	fields := map[string]any{"id": strconv.FormatInt(r.ID, 10), "type": "song", "startlogtime": r.StartedMS / 1000, "logtime": r.EventMS, "mainsite": "1", "mainsiteWeb": "1"}
	entry := playbackLog{Action: "play", Fields: fields}
	switch r.Phase {
	case "start":
		entry.Action = "startplay"
		fields["logtime"] = r.StartedMS
	case "playend", "ui", "interrupt", "exception":
		fields["end"], fields["time"], fields["wifi"], fields["download"] = r.Phase, r.Seconds, 0, 0
	default:
		return failure("query")
	}
	switch r.Source {
	case "album", "list":
		if r.SourceID <= 0 {
			return failure("query")
		}
	case "dailySongRecommend", "userfm", "":
		if r.SourceID != 0 {
			return failure("query")
		}
		if r.Source == "" {
			r.Source, r.SourceID = "track", r.ID
		}
	default:
		return failure("query")
	}
	fields["source"], fields["sourcetype"] = r.Source, r.Source
	if r.SourceID > 0 {
		id := strconv.FormatInt(r.SourceID, 10)
		fields["sourceId"], fields["content"] = id, "id="+id
	}
	if !send(entry) {
		return failure("api")
	}
	return reply{"reported": true}
}

func sendReport(entry playbackLog) bool {
	logs, err := json.Marshal([]playbackLog{entry})
	if err != nil {
		return false
	}
	// The helper dispatches SDK calls serially. Keep the upload bounded.
	previous := util.HTTPClientTimeout
	util.HTTPClientTimeout = 2 * time.Second
	defer func() { util.HTTPClientTimeout = previous }()
	const path = "/api/feedback/weblog"
	code, body, _ := util.CreateRequest("POST", "https://interface.music.163.com"+path,
		map[string]string{"logs": string(logs)}, &util.Options{Crypto: "eapi", Url: path})
	return reportAccepted(code, body)
}

func reportAccepted(code float64, body []byte) bool {
	// CreateRequest defaults to 200 when it cannot parse the response code.
	var result struct{ Code int }
	return decode(code, body, &result) && result.Code == 200
}
