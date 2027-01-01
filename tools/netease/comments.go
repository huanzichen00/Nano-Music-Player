package main

import (
	"strconv"
	"strings"
	"time"

	"github.com/go-musicfox/netease-music/service"
)

type commentText struct {
	User    struct{ Nickname string }
	Content string
}

type comment struct {
	commentText
	CommentID, Time, LikedCount int64
	BeReplied                   []commentText
}

func comments(r request) reply {
	if r.ID <= 0 || r.Offset < 0 {
		return failure("query")
	}
	id, offset := strconv.FormatInt(r.ID, 10), strconv.Itoa(r.Offset)
	var code float64
	var data []byte
	if r.Op == "hotcomments" {
		code, data = (&service.CommentHotService{ID: id, Type: "0", Limit: "20", Offset: offset}).CommentHot()
	} else {
		code, data = (&service.CommentMusicService{ID: id, Limit: "20", Offset: offset}).CommentMusic()
	}
	return commentsReply(r, code, data)
}

func commentsReply(r request, code float64, data []byte) reply {
	var result struct {
		Comments, HotComments []comment
		More, HasMore         bool
	}
	if code == 301 {
		return failure("login")
	}
	if !decode(code, data, &result) {
		return failure("api")
	}
	// The recent endpoint can include a second, partial set of popular
	// comments. Only use the requested feed and its own pagination flag.
	items, more := result.Comments, result.More
	if r.Op == "hotcomments" {
		items, more = result.HotComments, result.HasMore
	}
	if items == nil {
		return failure("api")
	}
	rows := []reply{}
	for _, c := range items {
		content := strings.TrimSpace(c.Content)
		if c.CommentID <= 0 || content == "" {
			continue
		}
		date := ""
		if c.Time > 0 {
			date = time.UnixMilli(c.Time).Format("2006-01-02 15:04")
		}
		row := reply{"id": c.CommentID, "author": c.User.Nickname, "text": content, "date": date, "upvotes": max(c.LikedCount, 0)}
		for _, parent := range c.BeReplied {
			if quote := strings.TrimSpace(parent.Content); quote != "" {
				row["quote"] = quote
				row["quoted_author"] = parent.User.Nickname
				break
			}
		}
		rows = append(rows, row)
	}
	return reply{"comments": rows, "more": more && len(items) > 0, "offset": r.Offset + len(items)}
}
