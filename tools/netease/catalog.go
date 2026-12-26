package main

import (
	"strconv"
	"strings"
	"time"

	"github.com/go-musicfox/netease-music/service"
)

type credit struct {
	ID   int64  `json:"id"`
	Name string `json:"name"`
}

type artist struct {
	credit
	AlbumSize int
	Alias     []string
}

type album struct {
	ID          int64
	Name        string
	Size        int
	PublishTime int64
	Artist      credit
	Artists     []credit
}

func validCredits(values []credit) []credit {
	rows := []credit{}
	for _, a := range values {
		if a.ID > 0 && a.Name != "" {
			rows = append(rows, a)
		}
	}
	return rows
}

func catalog(r request) reply {
	if r.Offset < 0 {
		return failure("query")
	}
	id, offset := strconv.FormatInt(r.ID, 10), strconv.Itoa(r.Offset)
	switch r.Op {
	case "search", "albums", "artists", "searchplaylists":
		if strings.TrimSpace(r.Query) == "" {
			return failure("query")
		}
		kind := map[string]string{"search": "1", "albums": "10", "artists": "100", "searchplaylists": "1000"}[r.Op]
		code, data := (&service.SearchService{S: r.Query, Type: kind, Limit: "50", Offset: offset}).Search()
		return searchReply(r, code, data)
	}
	if r.ID <= 0 {
		return failure("query")
	}
	switch r.Op {
	case "discography":
		code, data := (&service.ArtistAlbumService{ID: id, Limit: "50", Offset: offset}).ArtistAlbum()
		var result struct {
			HotAlbums []album
			More      bool
		}
		if decode(code, data, &result) {
			return albumsReply(result.HotAlbums, r.Offset, result.More)
		}
	case "album", "top":
		var code float64
		var data []byte
		if r.Op == "album" {
			code, data = (&service.AlbumService{ID: id}).Album()
		} else {
			code, data = (&service.ArtistTopSongService{Id: id}).ArtistTopSong()
		}
		var result struct{ Songs []song }
		if decode(code, data, &result) && result.Songs != nil {
			return songsReply(result.Songs, false)
		}
	}
	return failure("api")
}

func searchReply(r request, code float64, data []byte) reply {
	var result struct {
		Result *struct {
			Songs                                             []song
			Artists                                           []artist
			Albums                                            []album
			Playlists                                         []publicPlaylist
			SongCount, ArtistCount, AlbumCount, PlaylistCount int
		}
	}
	if !decode(code, data, &result) || result.Result == nil {
		return failure("api")
	}
	p := result.Result
	switch r.Op {
	case "artists":
		return artistsReply(p.Artists, r.Offset, r.Offset+len(p.Artists) < p.ArtistCount)
	case "searchplaylists":
		return publicLists(p.Playlists, r.Offset, r.Offset+len(p.Playlists) < p.PlaylistCount)
	case "albums":
		return albumsReply(p.Albums, r.Offset, r.Offset+len(p.Albums) < p.AlbumCount)
	default:
		next := r.Offset + len(p.Songs)
		rows := songsReply(p.Songs, len(p.Songs) > 0 && next < p.SongCount)
		rows["offset"] = next
		return rows
	}
}

func albumsReply(albums []album, offset int, more bool) reply {
	rows := []reply{}
	for _, a := range albums {
		if a.ID <= 0 || a.Name == "" {
			continue
		}
		var names []string
		for _, v := range a.Artists {
			if v.Name != "" {
				names = append(names, v.Name)
			}
		}
		if len(names) == 0 && a.Artist.Name != "" {
			names = append(names, a.Artist.Name)
		}
		date := ""
		if a.PublishTime > 0 {
			date = time.UnixMilli(a.PublishTime).In(time.FixedZone("CST", 8*3600)).Format("2006-01-02")
		}
		rows = append(rows, reply{"id": a.ID, "name": a.Name, "artist": strings.Join(names, " / "), "count": max(a.Size, 0), "date": date})
	}
	return reply{"albums": rows, "more": more && len(albums) > 0, "offset": offset + len(albums)}
}
