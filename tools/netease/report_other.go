//go:build !darwin

package main

import (
	"net/http"

	"github.com/go-musicfox/netease-music/util"
)

const reportOrigin = "https://clientlogusf.music.163.com"
const nativeReports = false

func reportOptions(_ string) *util.Options {
	return &util.Options{
		Crypto: "weapi", Ua: "pc", Url: reportPath,
		Cookies: []*http.Cookie{{Name: "os", Value: "pc"}},
		Headers: map[string]string{"Origin": "https://music.163.com"},
	}
}
