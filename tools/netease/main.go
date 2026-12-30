// nano-netease speaks one JSON request/response per line over private pipes.
// Neither SDK cookies nor QR keys are sent over the pipe.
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
	Op              string
	Query           string
	ID              int64
	Offset          int
	Public          bool
	Enabled         *bool
	Playlist        int64
	UID, Seconds    int64
	SourceID        int64 `json:"source_id"`
	StartedMS       int64 `json:"started_ms"`
	EventMS         int64 `json:"event_ms"`
	DurationMS      int64 `json:"duration_ms"`
	BitrateKbps     int   `json:"bitrate_kbps"`
	Source, Version string
	Phase           string
}

type session struct {
	login    *service.LoginQRService
	uid      int64
	store    credentialStore
	editable map[int64]bool
}

type playlist struct {
	ID       int64  `json:"id"`
	Name     string `json:"name"`
	Count    int    `json:"trackCount"`
	Editable bool   `json:"editable"`
}

type songAlbum struct {
	ID           int64
	Name, PicURL string
}

type song struct {
	ID             int64     `json:"id"`
	Title          string    `json:"name"`
	Duration       int64     `json:"dt"`
	Artists        []credit  `json:"ar"`
	Album          songAlbum `json:"al"`
	LegacyAlbum    songAlbum `json:"album"`
	LegacyArtists  []credit  `json:"artists"`
	LegacyDuration int64     `json:"duration"`
}

type reply map[string]any

func failure(reason string) reply { return reply{"error": reason} }

func decode(code float64, body []byte, dest any) bool {
	return code == 200 && json.Unmarshal(body, dest) == nil
}

func (s *session) execute(r request) reply {
	id := strconv.FormatInt(r.ID, 10)

	switch r.Op {
	case "login":
		s.login = &service.LoginQRService{}
		code, _, link, err := s.login.GetKey()
		if code == -462 {
			return s.verificationRequired()
		}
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
		return s.qrStatus(code, err)
	case "restore":
		return s.restore((&service.UserAccountService{}).AccountInfo)
	case "logout":
		if s.store != nil && !s.store.remove() {
			return failure("forget")
		}
		s.reset()
		return reply{"status": 0}
	case "report":
		return s.report(r, r.sendReport)
	case "ranking":
		return s.ranking(r.Query)
	case "createplaylist", "renameplaylist", "deleteplaylist":
		return s.manage(r, sendPlaylistChange)
	case "savedartists", "savedalbums", "favorite":
		return s.collection(r)
	case "comments", "hotcomments":
		return comments(r)
	case "charts", "tags", "popular", "topartists", "releases":
		return discover(r)
	case "search", "artists", "albums", "searchplaylists", "discography", "album", "top":
		return catalog(r)
	case "playlists", "daily", "recommended", "recent", "fm", "likes", "liked", "like", "edit", "similar":
		return s.personal(r)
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
		// Request both lyric timelines together. Keep the original endpoint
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
		Lrc, Tlyric, Romalrc, Yrc, Ytlrc, Yromalrc track
	}
	if !decode(code, data, &result) || (strings.TrimSpace(result.Lrc.Lyric) == "" && strings.TrimSpace(result.Yrc.Lyric) == "") {
		return nil
	}
	// Keep each annotation on its own timeline when both are supplied.
	first := func(primary, fallback track) string {
		if strings.TrimSpace(primary.Lyric) != "" {
			return primary.Lyric
		}
		return fallback.Lyric
	}
	return reply{
		"lyrics":      result.Lrc.Lyric,
		"yrc":         result.Yrc.Lyric,
		"ytlrc":       result.Ytlrc.Lyric,
		"yromalrc":    result.Yromalrc.Lyric,
		"translation": first(result.Tlyric, result.Ytlrc),
		"romaji":      first(result.Romalrc, result.Yromalrc),
	}
}

func songsReply(songs []song, more bool) reply {
	rows := make([]reply, 0, len(songs))
	for _, t := range songs {
		if item := songRow(t); item != nil {
			rows = append(rows, item)
		}
	}
	return reply{"songs": rows, "more": more}
}

func songRow(t song) reply {
	if t.ID <= 0 || t.Title == "" {
		return nil
	}
	if len(t.Artists) == 0 {
		t.Artists = t.LegacyArtists
	}
	if t.Album.ID == 0 && t.LegacyAlbum.ID > 0 {
		t.Album = t.LegacyAlbum
	}
	if t.Duration <= 0 {
		t.Duration = t.LegacyDuration
	}
	var artists []string
	for _, a := range t.Artists {
		artists = append(artists, a.Name)
	}
	return reply{"id": t.ID, "title": t.Title, "artist": strings.Join(artists, " / "),
		"album": t.Album.Name, "album_id": max(t.Album.ID, 0), "credits": validCredits(t.Artists), "art": t.Album.PicURL, "ms": max(t.Duration, 0)}
}

func playbackURL(id int64, body []byte) reply {
	var result struct {
		Data []struct {
			ID            int64
			URL           string
			Code          int
			FreeTrialInfo any
			Br            int
		}
	}
	if json.Unmarshal(body, &result) == nil {
		for _, t := range result.Data {
			if t.ID == id && t.Code == 200 && t.URL != "" && t.FreeTrialInfo == nil {
				return reply{"url": t.URL, "bitrate_kbps": max(0, t.Br) / 1000}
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
	s := session{store: systemStore()}
	s.reset()
	for {
		var r request
		if in.Decode(&r) != nil || out.Encode(s.execute(r)) != nil {
			return
		}
	}
}
