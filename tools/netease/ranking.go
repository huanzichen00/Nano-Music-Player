package main

import (
	"github.com/go-musicfox/netease-music/service"
	"strconv"
)

type listeningRecord struct {
	Song      song
	PlayCount *uint64
}

func (s *session) ranking(period string) reply {
	if s.uid <= 0 {
		return failure("login")
	}
	if period != "week" && period != "all" {
		return failure("query")
	}
	kind := "0"
	if period == "week" {
		kind = "1"
	}
	code, body := (&service.UserRecordService{UId: strconv.FormatInt(s.uid, 10), Type: kind}).UserRecord()
	return rankingReply(period, code, body)
}

func rankingReply(period string, code float64, body []byte) reply {
	var result struct {
		Code              int
		WeekData, AllData []listeningRecord
	}
	if code == 301 {
		return failure("login")
	}
	if !decode(code, body, &result) || result.Code != 200 {
		return failure("api")
	}
	items := result.WeekData
	if period == "all" {
		items = result.AllData
	}
	if items == nil {
		return failure("api")
	}
	rows := make([]reply, 0, len(items))
	for _, item := range items {
		// The service can omit playCount. Its score is a relative weight, not a count.
		if track := songRow(item.Song); track != nil {
			rows = append(rows, reply{"song": track, "plays": item.PlayCount})
		}
	}
	return reply{"ranking": rows}
}
