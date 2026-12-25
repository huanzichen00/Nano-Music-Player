package main

import "testing"

func TestCatalogSearchAndOffsets(t *testing.T) {
	artists := searchReply(request{Op: "artists", Offset: 50}, 200, []byte(`{"result":{"artistCount":53,"artists":[{"id":0},{"id":7,"name":"Example","alias":["X","Y"],"albumSize":3}]}}`))
	row := artists["artists"].([]reply)[0]
	if artists["offset"] != 52 || artists["more"] != true || row["id"] != int64(7) || row["alias"] != "X / Y" || row["albums"] != 3 {
		t.Fatal(artists)
	}
	albums := searchReply(request{Op: "albums"}, 200, []byte(`{"result":{"albumCount":1,"albums":[{"id":9,"name":"Title","artist":{"name":"Example"},"size":12,"publishTime":1704038400000}]}}`))
	row = albums["albums"].([]reply)[0]
	if albums["more"] != false || row["date"] != "2024-01-01" || row["artist"] != "Example" || row["count"] != 12 {
		t.Fatal(albums)
	}
	songs := searchReply(request{Op: "search"}, 200, []byte(`{"result":{"songCount":2,"songs":[{"id":11,"name":"Track","al":{"id":9},"ar":[{"id":7,"name":"A"},{"name":"B"}]},{}]}}`))
	row = songs["songs"].([]reply)[0]
	if songs["offset"] != 2 || row["album_id"] != int64(9) || row["artist"] != "A / B" || len(row["credits"].([]credit)) != 1 {
		t.Fatal(songs)
	}
}

func TestEmptyCatalogAndBadRequests(t *testing.T) {
	for _, op := range []string{"artists", "albums", "discography", "album", "top"} {
		if catalog(request{Op: op})["error"] != "query" {
			t.Fatal(op)
		}
	}
	if searchReply(request{Op: "albums"}, 200, []byte(`{}`))["error"] != "api" {
		t.Fatal("missing result")
	}
	albums := albumsReply(nil, 10, true)
	if albums["more"] != false || len(albums["albums"].([]reply)) != 0 {
		t.Fatal(albums)
	}
}
