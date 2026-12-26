package main

import (
	"encoding/json"
	"github.com/go-musicfox/netease-music/service"
	"strconv"
)

// A missing enabled flag reads membership. Explicit true/false performs
// exactly one subscription change, never an implicit toggle or retry.
func (s *session) collection(r request) reply {
	if s.uid == 0 {
		return failure("login")
	}
	if r.Offset < 0 {
		return failure("query")
	}
	offset, id := strconv.Itoa(r.Offset), strconv.FormatInt(r.ID, 10)
	var code float64
	var data []byte
	switch r.Op {
	case "savedartists":
		code, data = (&service.ArtistSublistService{Offset: offset, Limit: "50"}).ArtistSublist()
	case "savedalbums":
		code, data = (&service.AlbumSublistService{Offset: offset, Limit: "50"}).AlbumSublist()
	case "favorite":
		if r.ID <= 0 || (r.Query != "artist" && r.Query != "album") {
			return failure("query")
		}
		if r.Enabled == nil {
			if r.Query == "artist" {
				code, data = (&service.ArtistDetailDynamicService{Id: id}).ArtistDetailDynamic()
			} else {
				code, data = (&service.AlbumDetailDynamicService{ID: id}).AlbumDetailDynamic()
			}
		} else {
			t := "0"
			if *r.Enabled {
				t = "1"
			}
			if r.Query == "artist" {
				code, data = (&service.ArtistSubService{Id: id, T: t}).ArtistSub()
			} else {
				code, data = (&service.AlbumSubService{ID: id, T: t}).AlbumSub()
			}
		}
	default:
		return failure("query")
	}
	return collectionReply(r, code, data)
}

func collectionReply(r request, code float64, data []byte) reply {
	if code == 301 {
		return failure("login")
	}
	if code == -462 {
		return failure("verifyaccount")
	}
	var result struct {
		Code                           int
		Data                           json.RawMessage
		Count                          int
		HasMore, More, Followed, IsSub *bool
	}
	if !decode(code, data, &result) || result.Code != 200 {
		return failure("api")
	}
	if r.Op == "favorite" {
		saved := r.Enabled
		if saved == nil {
			saved = result.Followed
			if r.Query == "album" {
				saved = result.IsSub
			}
		}
		if saved == nil {
			return failure("api")
		}
		return reply{"favorite": r.ID, "saved": *saved}
	}
	more := func(n int) bool {
		if result.HasMore != nil {
			return *result.HasMore
		}
		if result.More != nil {
			return *result.More
		}
		return result.Count > r.Offset+n
	}
	if r.Op == "savedartists" {
		var rows []artist
		if json.Unmarshal(result.Data, &rows) == nil && rows != nil {
			return artistsReply(rows, r.Offset, more(len(rows)))
		}
	} else {
		var rows []album
		if json.Unmarshal(result.Data, &rows) == nil && rows != nil {
			return albumsReply(rows, r.Offset, more(len(rows)))
		}
	}
	return failure("api")
}
