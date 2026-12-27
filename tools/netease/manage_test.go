package main

import "testing"

func TestManageOwnedLists(t *testing.T) {
	s := session{uid: 1, editable: map[int64]bool{10: true, 20: false}}
	calls := 0
	send := func(r request) (float64, []byte) {
		calls++
		if r.Op == "createplaylist" && r.Query != "New" {
			t.Fatal("name")
		}
		return 200, []byte(`{"code":200,"playlist":{"id":30}}`)
	}
	for _, r := range []request{{Op: "renameplaylist", ID: 20, Query: "Other"}, {Op: "deleteplaylist", ID: 11}, {Op: "createplaylist", Query: " "}, {Op: "renameplaylist", ID: 10, Query: "a\nb"}} {
		if s.manage(r, send)["error"] == nil {
			t.Fatal(r)
		}
	}
	if calls != 0 {
		t.Fatal("rejected request sent")
	}
	if s.manage(request{Op: "createplaylist", Query: " New "}, send)["managed"] != int64(30) || !s.editable[30] || s.editable[20] {
		t.Fatal("create")
	}
	if s.manage(request{Op: "renameplaylist", ID: 10, Query: "Edit"}, send)["managed"] != int64(10) {
		t.Fatal("rename")
	}
	r := request{Op: "deleteplaylist", ID: 10}
	if s.manage(r, func(request) (float64, []byte) { return 200, []byte(`{"code":502}`) })["error"] != "api" || !s.editable[10] {
		t.Fatal("unexpected change")
	}
	if s.manage(r, send)["managed"] != int64(10) || s.editable[10] || calls != 3 {
		t.Fatal("delete")
	}
	if (&session{}).manage(r, send)["error"] != "login" {
		t.Fatal("anonymous")
	}
}

func TestCreateBeforeListingPlaylists(t *testing.T) {
	s := session{uid: 1}
	s.manage(request{Op: "createplaylist", Query: "New"}, func(request) (float64, []byte) {
		return 200, []byte(`{"code":200,"playlist":{"id":42}}`)
	})
	if !s.editable[42] {
		t.Fatal("new playlist should immediately accept edits")
	}
}

func TestPlaylistPrivacy(t *testing.T) {
	if playlistPrivacy(request{}.Public) != "10" || playlistPrivacy(true) != "0" {
		t.Fatal("only explicit public creation should use privacy 0")
	}
}
