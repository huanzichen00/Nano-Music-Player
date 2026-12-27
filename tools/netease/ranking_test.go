package main

import "testing"

func TestListeningRanking(t *testing.T) {
	body := []byte(`{"code":200,"weekData":[{"song":{"id":0}},{"song":{"id":8,"name":"Test","ar":[{"name":"Band"}]},"playCount":4}],"allData":[{"song":{"id":9,"name":"Other"},"score":100}]}`)
	week := rankingReply("week", 200, body)["ranking"].([]reply)
	if len(week) != 1 || *week[0]["plays"].(*uint64) != 4 || week[0]["song"].(reply)["artist"] != "Band" {
		t.Fatal(week)
	}
	all := rankingReply("all", 200, body)["ranking"].([]reply)
	if len(all) != 1 || all[0]["plays"].(*uint64) != nil {
		t.Fatal(all)
	}
	if (&session{}).ranking("week")["error"] != "login" || rankingReply("week", 200, []byte(`{"code":200}`))["error"] != "api" {
		t.Fatal("missing data")
	}
	if len(rankingReply("week", 200, []byte(`{"code":200,"weekData":[]}`))["ranking"].([]reply)) != 0 {
		t.Fatal("empty week")
	}
}
