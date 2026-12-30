package main

import (
	"encoding/json"
	"net/http"
	"net/http/cookiejar"
	"net/url"

	"github.com/go-musicfox/netease-music/service"
	"github.com/go-musicfox/netease-music/util"
)

// An absent entry is (nil, true). A denied Keychain read must not be
// mistaken for an expired login and silently replaced.
type credentialStore interface {
	read() ([]byte, bool)
	write([]byte) bool
	remove() bool
}

var origin = &url.URL{Scheme: "https", Host: "music.163.com", Path: "/"}
var savedNames = []string{"MUSIC_U", "__csrf", "sDeviceId", "NMTID", "MUSIC_R_T"}

// Musicfox copies outgoing cookies back into the jar, without Domain or
// Secure. In particular the EAPI lyric request rewrites MUSIC_U at / and
// makes a shared login host-only. Drop only redundant SDK copies. Cookies
// parsed from real Set-Cookie headers have Raw set and always pass through.
type sessionJar struct{ http.CookieJar }

func (j sessionJar) SetCookies(u *url.URL, cookies []*http.Cookie) {
	current := j.Cookies(u)
	keep := make([]*http.Cookie, 0, len(cookies))
	for _, c := range cookies {
		if c.Raw == "" && c.Domain == "" && c.MaxAge == 0 && c.Expires.IsZero() &&
			(c.Name == "MUSIC_U" || c.Name == "__csrf") && c.Value != "" &&
			util.CookieValueByName(current, c.Name, "") == c.Value {
			continue
		}
		keep = append(keep, c)
	}
	j.CookieJar.SetCookies(u, keep)
}

func (s *session) reset() {
	s.uid, s.login, s.editable = 0, nil, nil
	jar, _ := cookiejar.New(nil)
	util.SetGlobalCookieJar(sessionJar{jar})
	util.AddCookiesToJar(jar, map[string]string{"sDeviceId": util.GenerateSDeviceId()}, origin.String())
}

func (s *session) save() bool {
	if s.store == nil {
		return false
	}
	cookies := util.GetGlobalCookieJar().Cookies(origin)
	values := map[string]string{}
	for _, name := range savedNames {
		if v := util.CookieValueByName(cookies, name, ""); v != "" {
			values[name] = v
		}
	}
	if values["MUSIC_U"] == "" {
		return false
	}
	data, err := json.Marshal(values)
	return err == nil && s.store.write(data)
}

func (s *session) restore(info func() (float64, []byte)) reply {
	if s.store == nil {
		return reply{"status": 0}
	}
	data, ok := s.store.read()
	if !ok {
		return failure("keychain")
	}
	if len(data) == 0 {
		return reply{"status": 0}
	}
	var values map[string]string
	if json.Unmarshal(data, &values) != nil || values["MUSIC_U"] == "" {
		return failure("keychain")
	}
	s.reset()
	var cookies []*http.Cookie
	for _, name := range savedNames {
		if v := values[name]; v != "" {
			cookies = append(cookies, &http.Cookie{Name: name, Value: v, Domain: "music.163.com", Path: "/", Secure: true, HttpOnly: true})
		}
	}
	util.GetGlobalCookieJar().SetCookies(origin, cookies)
	return s.account(true, info)
}

func (s *session) account(restored bool, info func() (float64, []byte)) reply {
	code, data := info()
	var account struct {
		Profile struct {
			UserID   int64
			Nickname string
		}
	}
	if decode(code, data, &account) && account.Profile.UserID > 0 {
		s.uid = account.Profile.UserID
		return reply{"status": 803, "uid": s.uid, "user": account.Profile.Nickname, "remembered": restored || s.save()}
	}
	s.reset()
	if restored && (code == 301 || code == 200 && string(accountProfile(data)) == "null") {
		if !s.store.remove() {
			return failure("forget")
		}
		return failure("login")
	}
	return failure("api")
}

func accountProfile(data []byte) json.RawMessage {
	var response struct{ Profile json.RawMessage }
	if json.Unmarshal(data, &response) != nil {
		return nil
	}
	return response.Profile
}

// A verification challenge ends this QR attempt. The user can request a new
// code later. Keep the service's response body out of the UI and logs.
func (s *session) verificationRequired() reply {
	s.login = nil
	return failure("verification")
}

func (s *session) qrStatus(code float64, err error) reply {
	if code == -462 {
		return s.verificationRequired()
	}
	if err != nil {
		return failure("api")
	}
	switch code {
	case 800:
		s.login = nil
		return failure("expired")
	case 801, 802:
		return reply{"status": int(code)}
	case 803:
		s.login = nil
		return s.account(false, (&service.UserAccountService{}).AccountInfo)
	}
	return failure("api")
}
