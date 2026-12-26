package main

import (
	"strconv"
	"strings"

	"github.com/go-musicfox/netease-music/service"
)

// Public results never grant edit rights, even for a playlist owned by the
// listener. Only the signed-in user's playlist endpoint can do that.
type publicPlaylist struct {
	ID                    int64
	Name, UpdateFrequency string
	TrackCount            int
	Creator               struct{ Nickname string }
}

func publicLists(lists []publicPlaylist, offset int, more bool) reply {
	rows := []reply{}
	for _, p := range lists {
		if p.ID <= 0 || strings.TrimSpace(p.Name) == "" {
			continue
		}
		info := p.UpdateFrequency
		if info == "" {
			info = p.Creator.Nickname
		}
		rows = append(rows, reply{"id": p.ID, "name": p.Name, "trackCount": max(0, p.TrackCount), "info": info})
	}
	return reply{"lists": rows, "more": more && len(lists) > 0, "offset": offset + len(lists)}
}

func artistsReply(artists []artist, offset int, more bool) reply {
	rows := []reply{}
	for _, a := range artists {
		if a.ID <= 0 || a.Name == "" {
			continue
		}
		rows = append(rows, reply{"id": a.ID, "name": a.Name, "albums": max(a.AlbumSize, 0), "alias": strings.Join(a.Alias, " / ")})
	}
	return reply{"artists": rows, "more": more && len(artists) > 0, "offset": offset + len(artists)}
}

func discover(r request) reply {
	if r.Offset < 0 {
		return failure("query")
	}
	offset := strconv.Itoa(r.Offset)
	var code float64
	var data []byte
	switch r.Op {
	case "charts":
		code, data = (&service.ToplistService{}).Toplist()
	case "tags":
		code, data = (&service.PlaylistHotService{}).PlaylistHot()
	case "popular":
		code, data = (&service.TopPlaylistService{Cat: r.Query, Order: "hot", Offset: offset, Limit: "30"}).TopPlaylist()
	case "topartists":
		code, data = (&service.TopArtistsService{Offset: offset, Limit: "30"}).TopArtists()
	case "releases":
		switch r.Query {
		case "ALL", "ZH", "EA", "JP", "KR":
		default:
			return failure("query")
		}
		code, data = (&service.AlbumNewService{Area: r.Query, Offset: offset, Limit: "30"}).AlbumNew()
	default:
		return failure("query")
	}
	return discoveryReply(r, code, data)
}

func discoveryReply(r request, code float64, data []byte) reply {
	var result struct {
		List, Playlists []publicPlaylist
		Tags            []struct{ Name string }
		Artists         []artist
		Albums          []album
		More            bool
		Total           int
	}
	if !decode(code, data, &result) {
		return failure("api")
	}
	switch {
	case r.Op == "charts" && result.List != nil:
		return publicLists(result.List, 0, false)
	case r.Op == "popular" && result.Playlists != nil:
		return publicLists(result.Playlists, r.Offset, result.More)
	case r.Op == "topartists" && result.Artists != nil:
		return artistsReply(result.Artists, r.Offset, result.More)
	case r.Op == "releases" && result.Albums != nil:
		return albumsReply(result.Albums, r.Offset, r.Offset+len(result.Albums) < result.Total)
	case r.Op == "tags" && result.Tags != nil:
		tags := []string{}
		seen := map[string]bool{"全部": true}
		for _, t := range result.Tags {
			name := strings.TrimSpace(t.Name)
			if name != "" && !seen[name] {
				tags = append(tags, name)
				seen[name] = true
			}
		}
		return reply{"tags": tags}
	}
	return failure("api")
}
