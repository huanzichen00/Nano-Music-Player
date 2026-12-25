// nano-netease speaks one JSON request/response per line over private pipes.
// The SDK's cookie jar and QR key live only in this process.
package main

import (
	"encoding/json"
	"io"
	"log"
	"os"
	"strconv"
	"strings"
	"time"

	"github.com/go-musicfox/netease-music/service"
	"github.com/go-musicfox/netease-music/util"
	"github.com/skip2/go-qrcode"
)

type request struct {
	Op     string
	Query  string
	ID     int64
	Offset int
}

type session struct {
	login *service.LoginQRService
	uid   int64
}

type playlist struct {
	ID    int64  `json:"id"`
	Name  string `json:"name"`
	Count int    `json:"trackCount"`
}

type song struct {
	ID       int64                         `json:"id"`
	Title    string                        `json:"name"`
	Duration int64                         `json:"dt"`
	Artists  []struct{ Name string }       `json:"ar"`
	Album    struct{ Name, PicURL string } `json:"al"`
}

type reply map[string]any

func failure(reason string) reply { return reply{"error": reason} }

func decode(code float64, body []byte, dest any) bool {
	return code == 200 && json.Unmarshal(body, dest) == nil
}

func (s *session) execute(r request) reply {
	id := strconv.FormatInt(r.ID, 10)
	offset := strconv.Itoa(r.Offset)
	switch r.Op {
	case "login":
		s.login = &service.LoginQRService{}
		code, _, link, err := s.login.GetKey()
		if code == 200 && err == nil && link != "" && s.login.UniKey != "" {
			if qr, err := qrcode.New(link, qrcode.Medium); err == nil {
				return reply{"qr": qr.Bitmap()}
			}
		}
	case "check":
		if s.login == nil {
			return failure("expired")
		}
		code, _, err := s.login.CheckQR()
		if err != nil {
			break
		}
		switch code {
		case 800:
			return failure("expired")
		case 801, 802:
			return reply{"status": int(code)}
		case 803:
			s.login = nil
			code, data := (&service.UserAccountService{}).AccountInfo()
			var account struct {
				Profile struct {
					UserID   int64
					Nickname string
				}
			}
			if decode(code, data, &account) && account.Profile.UserID > 0 {
				s.uid = account.Profile.UserID
				return reply{"status": 803, "user": account.Profile.Nickname}
			}
		}
	case "search":
		if strings.TrimSpace(r.Query) == "" {
			return failure("query")
		}
		code, data := (&service.SearchService{S: r.Query, Limit: "50", Offset: offset}).Search()
		var result struct {
			Result struct {
				Songs     []song
				SongCount int
			}
		}
		if decode(code, data, &result) {
			return songsReply(result.Result.Songs, r.Offset+len(result.Result.Songs) < result.Result.SongCount)
		}
	case "playlists":
		if s.uid == 0 {
			return failure("login")
		}
		code, data := (&service.UserPlaylistService{Uid: strconv.FormatInt(s.uid, 10), Limit: "100", Offset: offset}).UserPlaylist()
		var result struct {
			Playlist []playlist
			More     bool
		}
		if decode(code, data, &result) {
			return reply{"lists": append([]playlist{}, result.Playlist...), "more": result.More}
		}
	case "tracks":
		code, data := (&service.PlaylistDetailService{Id: id}).PlaylistDetail()
		var result struct {
			Playlist struct {
				Tracks   []song
				TrackIDs []struct{ ID int64 }
			}
		}
		if !decode(code, data, &result) {
			break
		}
		p := result.Playlist
		if len(p.TrackIDs) <= len(p.Tracks) {
			return songsReply(p.Tracks, false)
		}
		// Large playlists may contain only the first few songs inline.
		if r.Offset < 0 || r.Offset >= len(p.TrackIDs) {
			return songsReply(nil, false)
		}
		end := min(r.Offset+200, len(p.TrackIDs))
		var ids []string
		for _, t := range p.TrackIDs[r.Offset:end] {
			ids = append(ids, strconv.FormatInt(t.ID, 10))
		}
		code, data = (&service.SongDetailService{Ids: strings.Join(ids, ",")}).SongDetail()
		var batch struct{ Songs []song }
		if decode(code, data, &batch) {
			out := songsReply(batch.Songs, end < len(p.TrackIDs))
			out["offset"] = end
			return out
		}
	case "url":
		code, data, err := (&service.SongUrlV1Service{ID: id, Level: service.Standard, EncodeType: "mp3", SkipUNM: true}).SongUrl()
		if err == nil && code == 200 {
			return playbackURL(r.ID, data)
		}
	case "lyrics":
		// Request all line-level tracks together. Keep the original endpoint
		// available when the newer service cannot supply an original timeline.
		if result := lyricReply((&service.LyricNewService{Id: id}).LyricNew()); result != nil {
			return result
		}
		if result := lyricReply((&service.LyricService{ID: id}).Lyric()); result != nil {
			return result
		}
		return reply{"lyrics": ""}
	}
	return failure("api")
}

func lyricReply(code float64, data []byte) reply {
	type track struct{ Lyric string }
	var result struct {
		Lrc, Tlyric, Romalrc, Ytlrc, Yromalrc track
	}
	if !decode(code, data, &result) || strings.TrimSpace(result.Lrc.Lyric) == "" {
		return nil
	}
	// Prefer the variants timed against lrc, not the word-level yrc timeline.
	first := func(primary, fallback track) string {
		if strings.TrimSpace(primary.Lyric) != "" {
			return primary.Lyric
		}
		return fallback.Lyric
	}
	return reply{
		"lyrics":      result.Lrc.Lyric,
		"translation": first(result.Tlyric, result.Ytlrc),
		"romaji":      first(result.Romalrc, result.Yromalrc),
	}
}

func songsReply(songs []song, more bool) reply {
	rows := make([]reply, 0, len(songs))
	for _, t := range songs {
		if t.ID <= 0 || t.Title == "" {
			continue
		}
		var artists []string
		for _, a := range t.Artists {
			artists = append(artists, a.Name)
		}
		rows = append(rows, reply{"id": t.ID, "title": t.Title, "artist": strings.Join(artists, " / "),
			"album": t.Album.Name, "art": t.Album.PicURL, "ms": max(t.Duration, 0)})
	}
	return reply{"songs": rows, "more": more}
}

func playbackURL(id int64, body []byte) reply {
	var result struct {
		Data []struct {
			ID            int64
			URL           string
			Code          int
			FreeTrialInfo any
		}
	}
	if json.Unmarshal(body, &result) == nil {
		for _, t := range result.Data {
			if t.ID == id && t.Code == 200 && t.URL != "" && t.FreeTrialInfo == nil {
				return reply{"url": t.URL}
			}
		}
	}
	return failure("unavailable")
}

func main() {
	log.SetOutput(io.Discard)
	util.HTTPClientTimeout = 12 * time.Second
	util.UNMSwitch = false
	in, out := json.NewDecoder(os.Stdin), json.NewEncoder(os.Stdout)
	var s session
	for {
		var r request
		if in.Decode(&r) != nil || out.Encode(s.execute(r)) != nil {
			return
		}
	}
}
