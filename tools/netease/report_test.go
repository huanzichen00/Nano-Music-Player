package main

import (
	"encoding/json"
	"testing"

	"github.com/go-musicfox/netease-music/service"
)

func TestReport(t *testing.T) {
	s := session{uid: 7}
	var r request
	if err := json.Unmarshal([]byte(`{"op":"report","uid":7,"id":23,"phase":"ui","seconds":19,"source":"list","source_id":42}`), &r); err != nil {
		t.Fatal(err)
	}
	var got *service.ReportService
	send := func(v *service.ReportService) bool { got = v; return true }
	if s.report(r, send)["reported"] != true || got.SourceId != "42" || got.ID != 23 || got.Time != 19 || got.EndType != "ui" || got.SourceType != "list" {
		t.Fatal(got)
	}
	r.Phase = "start"
	r.Seconds = 0
	if s.report(r, send)["reported"] != true || got.EndType != "start" {
		t.Fatal(got)
	}
	if s.report(r, func(*service.ReportService) bool { return false })["error"] != "api" {
		t.Fatal("lost failure")
	}
	for _, bad := range []request{
		{UID: 8, ID: 23, Phase: "start"}, {UID: 7, ID: 23, Phase: "ui"}, {UID: 7, Phase: "start"},
		{UID: 7, ID: 23, Phase: "start", Seconds: 3}, {UID: 7, ID: 23, Phase: "start", Source: "list"},
		{UID: 7, ID: 23, Phase: "unknown", Seconds: 3},
	} {
		got = nil
		if s.report(bad, send)["error"] == nil || got != nil {
			t.Fatal(bad)
		}
	}
	s.uid = 0
	r.UID = 0
	if s.report(r, send)["error"] != "login" {
		t.Fatal("guest")
	}
}
