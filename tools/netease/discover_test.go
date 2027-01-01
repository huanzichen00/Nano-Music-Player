package main

import "testing"

func TestPublicPlaylists(t *testing.T) {
	r := searchReply(request{Op: "searchplaylists", Offset: 50}, 200, []byte(`{"result":{"playlistCount":53,"playlists":[{"id":-1},{"id":17,"name":"List","creator":{"nickname":"User"},"editable":true,"trackCount":33}]}}`))
	lists := r["lists"].([]reply)
	if r["offset"] != 52 || r["more"] != true || len(lists) != 1 || lists[0]["info"] != "User" || lists[0]["editable"] != nil {
		t.Fatal(r)
	}
	charts := discoveryReply(request{Op: "charts"}, 200, []byte(`{"list":[{"id":8,"name":"Chart","trackCount":20,"updateFrequency":"Weekly"}]}`))
	if charts["more"] != false || charts["lists"].([]reply)[0]["info"] != "Weekly" {
		t.Fatal(charts)
	}
	tags := discoveryReply(request{Op: "tags"}, 200, []byte(`{"tags":[{"name":" "},{"name":"全部"},{"name":"Jazz"},{"name":"Jazz "}]}`))["tags"].([]string)
	if len(tags) != 1 || tags[0] != "Jazz" {
		t.Fatal(tags)
	}
}

func TestDiscoveryPages(t *testing.T) {
	for _, item := range []struct{ op, body string }{
		{"popular", `{"playlists":[{"id":1,"name":"Rock"}],"more":true}`},
		{"topartists", `{"artists":[{"id":1,"name":"Band"}],"more":true}`},
		{"releases", `{"albums":[{"id":1,"name":"Debut"}],"total":50}`},
	} {
		req := request{Op: item.op, Offset: 30}
		r := discoveryReply(req, 200, []byte(item.body))
		if r["offset"] != 31 || r["more"] != true {
			t.Fatal(item.op, r)
		}
		if discoveryReply(req, 200, []byte("{}"))["error"] != "api" {
			t.Fatal("missing array", item.op)
		}
	}
	if discover(request{Op: "releases", Query: "bad"})["error"] != "query" || catalog(request{Op: "searchplaylists"})["error"] != "query" {
		t.Fatal("query")
	}
}
