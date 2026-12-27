package main

import (
	"strconv"
	"time"

	"github.com/go-musicfox/netease-music/service"
	"github.com/go-musicfox/netease-music/util"
)

func (s *session) report(r request, send func(*service.ReportService) bool) reply {
	if s.uid <= 0 || r.UID != s.uid {
		return failure("login")
	}
	if r.ID <= 0 || r.Seconds < 0 || (r.Phase == "start") != (r.Seconds == 0) {
		return failure("query")
	}
	switch r.Phase {
	case "start", "playend", "ui", "interrupt", "exception":
	default:
		return failure("query")
	}
	report := &service.ReportService{ID: r.ID, Type: "song", Time: r.Seconds, EndType: r.Phase, SourceType: r.Source}
	switch r.Source {
	case "album", "list":
		if r.SourceID <= 0 {
			return failure("query")
		}
		report.SourceId = strconv.FormatInt(r.SourceID, 10)
	case "dailySongRecommend", "userfm", "":
		if r.SourceID != 0 {
			return failure("query")
		}
	default:
		return failure("query")
	}
	if !send(report) {
		return failure("api")
	}
	return reply{"reported": true}
}

func sendReport(report *service.ReportService) bool {
	// The helper dispatches SDK calls serially. Limit the wait behind a log upload.
	previous := util.HTTPClientTimeout
	util.HTTPClientTimeout = 2 * time.Second
	defer func() { util.HTTPClientTimeout = previous }()
	call := report.Playend
	if report.EndType == "start" {
		call = report.Playstart
	}
	code, _, err := call()
	return err == nil && code == 200
}
