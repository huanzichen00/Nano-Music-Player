package main

import (
	"bytes"
	"crypto/rand"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"mime/multipart"
	"net/http"
	"net/textproto"
	"net/url"
	"slices"
	"strconv"
	"syscall"
	"time"

	"github.com/go-musicfox/netease-music/util"
)

const reportOrigin = "https://clientlog3.music.163.com"
const reportPath = "/api/clientlog/encrypt/upload?multiupload=true"

func (r request) reportEvent() (playbackLog, bool) {
	if r.StartedMS <= 0 || r.EventMS <= 0 || r.DurationMS < 0 || r.BitrateKbps < 0 || r.Version == "" {
		return playbackLog{}, false
	}
	id := strconv.FormatInt(r.ID, 10)
	fields := map[string]any{"id": id, "type": "song", "file": 4, "download": 0}
	if r.DurationMS > 0 {
		fields["resource_time"] = r.DurationMS / 1000
	}
	if r.BitrateKbps > 0 {
		fields["bitrate"] = r.BitrateKbps
	}
	switch r.Source {
	case "list", "album":
		if r.SourceID <= 0 {
			return playbackLog{}, false
		}
		fields["sourceId"] = strconv.FormatInt(r.SourceID, 10)
	case "dailySongRecommend", "userfm", "":
		if r.SourceID != 0 {
			return playbackLog{}, false
		}
	default:
		return playbackLog{}, false
	}
	if r.Source == "" {
		fields["source"], fields["sourceId"] = "track", id
	} else {
		fields["source"] = r.Source
	}
	fields["sourcetype"] = "track"
	switch r.Phase {
	case "start":
		return playbackLog{"_plv", fields}, true
	case "playend", "ui", "interrupt", "exception":
		fields["time"], fields["realtime"], fields["end"] = r.Seconds, r.Seconds, r.Phase
		return playbackLog{"_pld", fields}, true
	}
	return playbackLog{}, false
}

// The upload is authenticated only against the NetEase log origin. The
// HTTP client must not follow redirects, persist response cookies or retry.
func (r request) sendReport(entry playbackLog) reply {
	return r.uploadLog(entry, http.DefaultTransport)
}

func (r request) uploadLog(entry playbackLog, transport http.RoundTripper) reply {
	target, _ := url.Parse(reportOrigin + reportPath)
	cookies := util.GetGlobalCookieJar().Cookies(target)
	login := util.CookieValueByName(cookies, "MUSIC_U", "")
	if login == "" {
		return reply{"report_failure": "session"}
	}
	version, _ := syscall.Sysctl("kern.osproductversion")
	// Only the session and stable identifiers scoped to this host belong in
	// the service envelope. Never include the local account store or paths.
	meta := map[string]string{"os": "osx", "osver": version, "appver": r.Version, "MUSIC_U": login}
	if id := util.CookieValueByName(cookies, "sDeviceId", ""); id != "" {
		meta["deviceId"] = id
	}
	if id := util.CookieValueByName(cookies, "NMTID", ""); id != "" {
		meta["NMTID"] = id
	}
	fields, err := json.Marshal(entry.Fields)
	if err != nil {
		return reply{"report_failure": "invalid"}
	}
	raw, err := json.Marshal(meta)
	if err != nil {
		return reply{"report_failure": "invalid"}
	}
	record := fmt.Appendf(nil, "%d\x01%s\x01%s", r.EventMS/1000, entry.Action, fields)
	payload, err := encodeLog(raw, record)
	if err != nil {
		return reply{"report_failure": "invalid"}
	}

	var nonce [8]byte
	if _, err = rand.Read(nonce[:]); err != nil {
		return reply{"report_failure": "invalid"}
	}
	name := fmt.Sprintf("op_%d_0_%d", 10000+binary.LittleEndian.Uint32(nonce[:4])%90000, 1+uint64(binary.LittleEndian.Uint32(nonce[4:])))
	var body bytes.Buffer
	form := multipart.NewWriter(&body)
	part, err := form.CreatePart(textproto.MIMEHeader{
		"Content-Disposition": {fmt.Sprintf(`form-data; name="file"; filename="%s"`, name)},
		"Content-Type":        {"multipart/form-data"},
	})
	if err != nil {
		return reply{"report_failure": "invalid"}
	}
	if _, err = part.Write(payload); err != nil || form.Close() != nil {
		return reply{"report_failure": "invalid"}
	}
	req, err := http.NewRequest(http.MethodPost, target.String(), &body)
	if err != nil {
		return reply{"report_failure": "invalid"}
	}
	req.Header.Set("Content-Type", form.FormDataContentType())
	req.Header.Set("User-Agent", "NanoMusicPlayer/"+r.Version+" (macOS)")
	req.AddCookie(&http.Cookie{Name: "MUSIC_U", Value: login})
	client := http.Client{Transport: transport, Timeout: 2 * time.Second, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	response, err := client.Do(req)
	if err != nil {
		return reply{"report_failure": "transport"}
	}
	defer response.Body.Close()
	if response.StatusCode < 200 || response.StatusCode >= 300 {
		return reply{"report_failure": "service", "code": response.StatusCode}
	}
	data, err := io.ReadAll(io.LimitReader(response.Body, 16385))
	if err != nil || len(data) > 16384 {
		return reply{"report_failure": "response"}
	}
	result := reportResponse(200, data)
	if result["reported"] != true {
		return result
	}
	var receipt struct {
		Data struct{ Successfiles []string }
	}
	if json.Unmarshal(data, &receipt) != nil || !slices.Contains(receipt.Data.Successfiles, name) {
		return reply{"report_failure": "receipt", "code": result["code"]}
	}
	return result
}
