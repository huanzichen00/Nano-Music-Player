package main

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestSeparateCommentFeeds(t *testing.T) {
	body := []byte(`{"more":true,"hasMore":false,"comments":[{"commentId":12345678901,"content":" text\nline ","time":1704038400000,"likedCount":24,"user":{"nickname":"A","userId":42},"beReplied":[{"content":null},{"user":{"nickname":"B"},"content":"earlier"}],"ipLocation":{"location":"omit"}},{"commentId":1,"content":null}],"hotComments":[{"commentId":3,"content":"popular"}]}`)
	recent := commentsReply(request{Op: "comments", Offset: 20}, 200, body)
	rows := recent["comments"].([]reply)
	if len(rows) != 1 || rows[0]["text"] != "text\nline" || rows[0]["upvotes"] != int64(24) || rows[0]["author"] != "A" || rows[0]["quoted_author"] != "B" || rows[0]["quote"] != "earlier" || rows[0]["date"] == "" || recent["offset"] != 22 || recent["more"] != true {
		t.Fatal(recent)
	}
	encoded, _ := json.Marshal(recent)
	if strings.Contains(string(encoded), "omit") || strings.Contains(string(encoded), "userId") {
		t.Fatal("unexpected user metadata")
	}
	hot := commentsReply(request{Op: "hotcomments"}, 200, body)
	if hot["more"] != false || hot["offset"] != 1 || hot["comments"].([]reply)[0]["text"] != "popular" {
		t.Fatal(hot)
	}
}

func TestEmptyComments(t *testing.T) {
	req := request{Op: "hotcomments", ID: 1}
	if commentsReply(req, 200, []byte(`{"hotComments":[],"hasMore":true}`))["more"] != false {
		t.Fatal("empty page")
	}
	if commentsReply(req, 200, []byte(`{"comments":[]}`))["error"] != "api" || commentsReply(req, 301, nil)["error"] != "login" {
		t.Fatal("wrong feed")
	}
	if comments(request{Op: "comments"})["error"] != "query" || comments(request{Op: "comments", ID: 7, Offset: -1})["error"] != "query" {
		t.Fatal("invalid request")
	}
}
