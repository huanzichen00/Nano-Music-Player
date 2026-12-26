package main

import "testing"

func TestSavedCollections(t *testing.T) {
	artists := collectionReply(request{Op: "savedartists", Offset: 50}, 200, []byte(`{"code":200,"count":52,"data":[{"id":5,"name":"A","albumSize":3}]}`))
	if artists["more"] != true || artists["offset"] != 51 || artists["artists"].([]reply)[0]["name"] != "A" {
		t.Fatal(artists)
	}
	albums := collectionReply(request{Op: "savedalbums"}, 200, []byte(`{"code":200,"hasMore":false,"count":51,"data":[{"id":2,"name":"B","artists":[{"name":"A"}]}]}`))
	if albums["more"] != false || albums["albums"].([]reply)[0]["artist"] != "A" {
		t.Fatal(albums)
	}
	for _, op := range []string{"savedalbums", "savedartists", "favorite"} {
		if (&session{}).execute(request{Op: op})["error"] != "login" {
			t.Fatal(op)
		}
	}
}

func TestMembershipResponses(t *testing.T) {
	r := request{Op: "favorite", Query: "artist", ID: 7}
	if collectionReply(r, 200, []byte(`{"code":200,"followed":false}`))["saved"] != false {
		t.Fatal("artist")
	}
	r.Query = "album"
	if collectionReply(r, 200, []byte(`{"code":200,"isSub":true}`))["saved"] != true {
		t.Fatal("album")
	}
	if collectionReply(r, 200, []byte(`{"code":200}`))["error"] != "api" {
		t.Fatal("missing status")
	}
	for _, v := range []bool{true, false} {
		r.Enabled = &v
		out := collectionReply(r, 200, []byte(`{"code":200}`))
		if out["saved"] != v || out["favorite"] != r.ID || collectionReply(r, 200, []byte(`{"code":500}`))["error"] != "api" {
			t.Fatal(out)
		}
	}
}
