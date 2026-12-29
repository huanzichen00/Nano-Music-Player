package main

import (
	"net/http"
	"syscall"

	"github.com/go-musicfox/netease-music/util"
)

const reportOrigin = "https://clientlog.music.163.com"
const nativeReports = true

func reportOptions(version string) *util.Options {
	osVersion, err := syscall.Sysctl("kern.osproductversion")
	if err != nil || osVersion == "" {
		osVersion = "unknown"
	}
	// Override the SDK's mobile defaults only for this upload.
	return &util.Options{
		Crypto: "eapi", Ua: "pc", Url: reportPath,
		Headers: map[string]string{"User-Agent": "NanoMusicPlayer/" + version + " (macOS)"},
		Cookies: []*http.Cookie{
			{Name: "os", Value: "osx"}, {Name: "osver", Value: osVersion}, {Name: "appver", Value: version},
		},
	}
}
