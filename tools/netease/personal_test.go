package main

import (
	"strings"
	"testing"
)

func TestPersonalFeeds(t *testing.T) {
	const old = `{"id":55,"name":"old","artists":[{"id":1,"name":"Artist"}],"duration":111,"album":{"id":9,"name":"Album","picUrl":"cover"}}`
	const current = `{"id":55,"name":"new","ar":[{"name":"Artist"}],"dt":111,"al":{"id":9,"name":"Album","picUrl":"cover"}}`
	for op, body := range map[string]string{
		"fm":      `{"data":[` + old + `]}`,
		"daily":   `{"data":{"dailySongs":[` + current + `]}}`,
		"similar": `{"songs":[` + old + `]}`,
		"recent":  `{"data":{"list":[{"data":` + current + `},{"data":null}]}}`,
	} {
		rows := feedReply(op, 200, []byte(body))["songs"].([]reply)
		if len(rows) != 1 || rows[0]["artist"] != "Artist" || rows[0]["ms"] != int64(111) || rows[0]["album_id"] != int64(9) {
			t.Fatal(op, rows)
		}
		if feedReply(op, 200, []byte("{}"))["error"] != "api" {
			t.Fatal("missing field", op)
		}
	}
	lists := feedReply("recommended", 200, []byte(`{"recommend":[{"id":13,"name":"Daily","songCount":42}]}`))["lists"].([]playlist)
	if len(lists) != 1 || lists[0].Count != 42 || lists[0].Editable {
		t.Fatal(lists)
	}
}

func TestPersonalActions(t *testing.T) {
	s := session{}
	for _, op := range []string{"daily", "recommended", "recent", "fm", "likes", "liked", "like", "edit"} {
		if s.execute(request{Op: op})["error"] != "login" {
			t.Fatal(op)
		}
	}
	s.uid = 7
	data := []byte(`{"playlist":[{"id":1,"userId":7,"specialType":5},{"id":2,"userId":7},{"id":3,"userId":8}]}`)
	lists := s.playlists(0, 200, data)["lists"].([]playlist)
	if lists[0].Editable || !lists[1].Editable || lists[2].Editable {
		t.Fatal(lists)
	}
	enable := false
	r := request{Op: "edit", ID: 13, Playlist: 3, Enabled: &enable}
	if s.execute(r)["error"] != "query" || s.execute(request{Op: "like", ID: 13})["error"] != "query" {
		t.Fatal("permission")
	}
	for _, body := range []string{`{"code":502}`, `{"code":200,"body":{"code":502}}`, `{}`} {
		if changeReply(r, 200, []byte(body))["error"] != "api" {
			t.Fatal(body)
		}
	}
	if out := changeReply(r, 200, []byte(`{"code":200}`)); out["changed"] != int64(13) || out["enabled"] != false {
		t.Fatal(out)
	}
}

func TestLikedPage(t *testing.T) {
	data := []byte(`{"ids":[9,7,2,` + strings.Repeat("3,", 197) + `4]}`)
	out := likedReply(request{Op: "liked"}, 200, data, func(ids string) (float64, []byte) {
		if !strings.HasPrefix(ids, "9,7,2,") || len(strings.Split(ids, ",")) != 200 {
			t.Fatal(ids)
		}
		return 200, []byte(`{"songs":[{"id":2,"name":"two"},{"id":9,"name":"nine"}]}`)
	})
	songs := out["songs"].([]reply)
	if out["more"] != true || out["offset"] != 200 || len(songs) != 2 || songs[0]["id"] != int64(9) {
		t.Fatal(out)
	}
}

func TestRecentTimesStayBoundToValidSongs(t *testing.T) {
	body := []byte(`{"data":{"list":[{"data":null,"playTime":1},{"data":{"id":13,"name":"A"}},{"data":{"id":42,"name":"B"},"playTime":1700000000123}]}}`)
	got := feedReply("recent", 200, body)
	times := got["play_times"].([][2]int64)
	if len(got["songs"].([]reply)) != 2 || len(times) != 1 || times[0] != [2]int64{42, 1700000000123} {
		t.Fatal(got)
	}
}
