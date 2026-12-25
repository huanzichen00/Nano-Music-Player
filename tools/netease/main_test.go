package main

import (
	"encoding/json"
	"testing"
)

func TestMetadata(t *testing.T) {
	var songs []song
	if !decode(200, []byte(`[{"id":9000000001,"name":"Title","dt":4567,"ar":[{"name":"A"},{"name":"B"}],"al":{"name":"Album","picUrl":"cover"}},{"id":0}]`), &songs) {
		t.Fatal("decode")
	}
	result := songsReply(songs, true)
	rows := result["songs"].([]reply)
	if len(rows) != 1 || rows[0]["id"] != int64(9000000001) || rows[0]["artist"] != "A / B" ||
		rows[0]["art"] != "cover" || rows[0]["ms"] != int64(4567) || result["more"] != true {
		t.Fatal(result)
	}
}

func TestOnlyRequestedFullPlayback(t *testing.T) {
	for _, row := range []string{
		`{"id":2,"code":200,"url":"other"}`,
		`{"id":1,"code":403,"url":"denied"}`,
		`{"id":1,"code":200,"url":null}`,
		`{"id":1,"code":200,"url":"sample","freeTrialInfo":{"end":30}}`,
	} {
		if result := playbackURL(1, []byte(`{"data":[`+row+`]}`)); result["error"] != "unavailable" {
			t.Fatal(result)
		}
	}
	got := playbackURL(1, []byte(`{"data":[{"id":1,"code":200,"url":"ok","freeTrialInfo":null}]}`))
	if got["url"] != "ok" {
		t.Fatal(got)
	}
}

func TestAnonymousSession(t *testing.T) {
	var s session
	for _, op := range []string{"check", "playlists", "search"} {
		if s.execute(request{Op: op})["error"] == nil {
			t.Fatal(op)
		}
	}
	var r request
	if err := json.Unmarshal([]byte(`{"op":"tracks","id":42,"offset":200}`), &r); err != nil || r.ID != 42 || r.Offset != 200 {
		t.Fatal(r)
	}
}
