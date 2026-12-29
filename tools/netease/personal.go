package main

import (
	"strconv"
	"strings"

	"github.com/go-musicfox/netease-music/service"
)

func (s *session) personal(r request) reply {
	if r.Offset < 0 {
		return failure("query")
	}
	id := strconv.FormatInt(r.ID, 10)
	if r.Op == "similar" && r.ID > 0 {
		code, data := (&service.SimiSongService{ID: id}).SimiSong()
		return feedReply(r.Op, code, data)
	}
	if s.uid == 0 {
		return failure("login")
	}
	uid := strconv.FormatInt(s.uid, 10)
	var code float64
	var data []byte
	switch r.Op {
	case "playlists":
		code, data = (&service.UserPlaylistService{Uid: uid, Limit: "100", Offset: strconv.Itoa(r.Offset)}).UserPlaylist()
		return s.playlists(r.Offset, code, data)
	case "daily":
		code, data = (&service.RecommendSongsService{}).RecommendSongs()
	case "fm":
		code, data = (&service.PersonalFmService{}).PersonalFm()
	case "recommended":
		code, data = (&service.RecommendResourceService{}).RecommendResource()
	case "recent":
		var err error
		code, data, err = (&service.RecordRecentSongsService{}).RecordRecentSongs()
		if err != nil {
			return failure("api")
		}
	case "liked", "likes":
		code, data = (&service.LikeListService{UID: uid}).LikeList()
		return likedReply(r, code, data, func(ids string) (float64, []byte) {
			return (&service.SongDetailService{Ids: ids}).SongDetail()
		})
	case "like", "edit":
		if r.ID <= 0 || r.Enabled == nil {
			return failure("query")
		}
		if r.Op == "like" {
			code, data = (&service.LikeService{ID: id, L: strconv.FormatBool(*r.Enabled)}).Like()
		} else {
			if !s.editable[r.Playlist] {
				return failure("query")
			}
			op := "add"
			if !*r.Enabled {
				op = "del"
			}
			code, data = (&service.PlaylistTracksService{Op: op, Pid: strconv.FormatInt(r.Playlist, 10), TrackIds: []string{id}}).PlaylistTracks()
		}
		return changeReply(r, code, data)
	}
	return feedReply(r.Op, code, data)
}

func changeReply(r request, code float64, data []byte) reply {
	var response struct {
		Code int
		Body *struct{ Code int }
	}
	if code == 301 {
		return failure("login")
	}
	if !decode(code, data, &response) || response.Code != 200 || response.Body != nil && response.Body.Code != 200 {
		return failure("api")
	}
	return reply{"changed": r.ID, "enabled": *r.Enabled}
}

func (s *session) playlists(offset int, code float64, data []byte) reply {
	var result struct {
		Playlist []struct {
			playlist
			UserID      int64
			SpecialType int
			Subscribed  bool
		}
		More bool
	}
	if code == 301 {
		return failure("login")
	}
	if !decode(code, data, &result) || result.Playlist == nil {
		return failure("api")
	}
	if offset == 0 || s.editable == nil {
		s.editable = make(map[int64]bool)
	}
	rows := []playlist{}
	for _, p := range result.Playlist {
		p.Editable = p.ID > 0 && p.UserID == s.uid && !p.Subscribed && p.SpecialType == 0
		s.editable[p.ID] = p.Editable
		rows = append(rows, p.playlist)
	}
	return reply{"lists": rows, "more": result.More}
}

func feedReply(op string, code float64, data []byte) reply {
	if code == 301 {
		return failure("login")
	}
	var songs []song
	switch op {
	case "daily":
		var result struct {
			Data      struct{ DailySongs []song }
			Recommend []song
		}
		if decode(code, data, &result) {
			songs = result.Data.DailySongs
			if songs == nil {
				songs = result.Recommend
			}
		}
	case "fm":
		var result struct{ Data []song }
		if decode(code, data, &result) {
			songs = result.Data
		}
	case "similar":
		var result struct{ Songs []song }
		if decode(code, data, &result) {
			songs = result.Songs
		}
	case "recent":
		var result struct {
			Data struct {
				List []struct {
					Data     song
					PlayTime int64
				}
			}
		}
		if decode(code, data, &result) && result.Data.List != nil {
			times := make([][2]int64, 0, len(result.Data.List))
			rows := make([]reply, 0, len(result.Data.List))
			for _, item := range result.Data.List {
				if row := songRow(item.Data); row != nil {
					rows = append(rows, row)
					if item.PlayTime > 0 {
						times = append(times, [2]int64{item.Data.ID, item.PlayTime})
					}
				}
			}
			return reply{"songs": rows, "more": false, "play_times": times}
		}
	case "recommended":
		var result struct {
			Recommend []struct {
				ID                    int64
				Name                  string
				TrackCount, SongCount int
			}
		}
		if decode(code, data, &result) && result.Recommend != nil {
			rows := []playlist{}
			for _, p := range result.Recommend {
				if p.ID > 0 && p.Name != "" {
					rows = append(rows, playlist{ID: p.ID, Name: p.Name, Count: max(p.TrackCount, p.SongCount, 0)})
				}
			}
			return reply{"lists": rows, "more": false}
		}
	}
	if songs == nil {
		return failure("api")
	}
	return songsReply(songs, false)
}

func likedReply(r request, code float64, data []byte, details func(string) (float64, []byte)) reply {
	var result struct{ IDs []int64 }
	if code == 301 {
		return failure("login")
	}
	if !decode(code, data, &result) || result.IDs == nil {
		return failure("api")
	}
	if r.Op == "likes" {
		return reply{"likes": result.IDs}
	}
	if r.Offset >= len(result.IDs) {
		return songsReply(nil, false)
	}
	end := min(r.Offset+200, len(result.IDs))
	ids := result.IDs[r.Offset:end]
	var query []string
	for _, id := range ids {
		query = append(query, strconv.FormatInt(id, 10))
	}
	code, data = details(strings.Join(query, ","))
	var batch struct{ Songs []song }
	if !decode(code, data, &batch) || batch.Songs == nil {
		return failure("api")
	}
	byID := make(map[int64]song)
	for _, track := range batch.Songs {
		byID[track.ID] = track
	}
	var ordered []song
	for _, id := range ids {
		if track, ok := byID[id]; ok {
			ordered = append(ordered, track)
		}
	}
	out := songsReply(ordered, end < len(result.IDs))
	out["offset"] = end
	return out
}
