package main

import (
	"encoding/json"
	"testing"
)

func TestReport(t *testing.T) {
	s := session{uid: 7}
	var r request
	if err := json.Unmarshal([]byte(`{"op":"report","uid":7,"id":23,"phase":"ui","seconds":19,"source":"list","source_id":42,"started_ms":1700000000123,"event_ms":1700000020123}`), &r); err != nil {
		t.Fatal(err)
	}
	var got playbackLog
	send := func(v playbackLog) bool { got = v; return true }
	if s.report(r, send)["reported"] != true || got.Action != "play" || got.Fields["sourceId"] != "42" || got.Fields["id"] != "23" || got.Fields["time"] != int64(19) || got.Fields["end"] != "ui" || got.Fields["source"] != "list" || got.Fields["startlogtime"] != int64(1700000000) || got.Fields["logtime"] != r.EventMS {
		t.Fatal(got)
	}
	r.Phase = "start"
	r.Seconds = 0
	if s.report(r, send)["reported"] != true || got.Action != "startplay" || got.Fields["time"] != nil || got.Fields["logtime"] != r.StartedMS {
		t.Fatal(got)
	}
	if s.report(r, func(playbackLog) bool { return false })["error"] != "api" {
		t.Fatal("lost failure")
	}
	for _, bad := range []request{
		{UID: 8, ID: 23, Phase: "start"}, {UID: 7, ID: 23, Phase: "ui"}, {UID: 7, Phase: "start"},
		{UID: 7, ID: 23, Phase: "start", Seconds: 3}, {UID: 7, ID: 23, Phase: "start", Source: "list"},
		{UID: 7, ID: 23, Phase: "unknown", Seconds: 3},
	} {
		bad.StartedMS, bad.EventMS = r.StartedMS, r.EventMS
		got = playbackLog{}
		if s.report(bad, send)["error"] == nil || got.Action != "" {
			t.Fatal(bad)
		}
	}
	s.uid = 0
	r.UID = 0
	if s.report(r, send)["error"] != "login" {
		t.Fatal("guest")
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
