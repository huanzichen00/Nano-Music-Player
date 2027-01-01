package main

import (
	"github.com/go-musicfox/netease-music/service"
	"github.com/go-musicfox/netease-music/util"
	"strconv"
	"strings"
	"unicode"
)

func (s *session) manage(r request, send func(request) (float64, []byte)) reply {
	if s.uid == 0 {
		return failure("login")
	}
	switch r.Op {
	case "createplaylist":
		if r.ID != 0 {
			return failure("query")
		}
	case "deleteplaylist", "renameplaylist":
		if r.ID <= 0 || !s.editable[r.ID] {
			return failure("readonly")
		}
	default:
		return failure("query")
	}
	r.Query = strings.TrimSpace(r.Query)
	if r.Op != "deleteplaylist" && (r.Query == "" || strings.IndexFunc(r.Query, unicode.IsControl) >= 0) {
		return failure("query")
	}
	code, data := send(r)
	if code == 301 {
		return failure("login")
	}
	if code == -462 {
		return failure("verifyaccount")
	}
	var out struct {
		Code     int
		Playlist struct{ ID int64 }
	}
	if !decode(code, data, &out) || out.Code != 200 {
		return failure("api")
	}
	if r.Op == "createplaylist" {
		if out.Playlist.ID <= 0 {
			return failure("api")
		}
		r.ID = out.Playlist.ID
		if s.editable == nil {
			s.editable = make(map[int64]bool)
		}
		s.editable[r.ID] = true
	} else if r.Op == "deleteplaylist" {
		delete(s.editable, r.ID)
	}
	return reply{"managed": r.ID}
}

func playlistPrivacy(public bool) string {
	if public {
		return "0"
	}
	return "10"
}

func sendPlaylistChange(r request) (float64, []byte) {
	id := strconv.FormatInt(r.ID, 10)
	switch r.Op {
	case "createplaylist":
		return (&service.PlaylistCreateService{Name: r.Query, Privacy: playlistPrivacy(r.Public)}).PlaylistCreate()
	case "renameplaylist":
		// The SDK's name update service hardcodes HTTP. Use its request
		// implementation with the same endpoint over HTTPS.
		const path = "/api/playlist/update/name"
		code, body, _ := util.CreateRequest("POST", "https://interface3.music.163.com/eapi/playlist/update/name", map[string]string{"id": id, "name": r.Query}, &util.Options{Crypto: "eapi", Url: path})
		return code, body
	case "deleteplaylist":
		return (&service.PlaylistDeleteService{ID: id}).PlaylistDelete()
	}
	return 0, nil
}
