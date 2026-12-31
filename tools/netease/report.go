package main

import "encoding/json"

type playbackLog struct {
	Action string         `json:"action"`
	Fields map[string]any `json:"json"`
}

func (s *session) report(r request, send func(playbackLog) reply) reply {
	if s.uid <= 0 || r.UID != s.uid {
		return failure("login")
	}
	if r.ID <= 0 || r.Seconds < 0 || (r.Phase == "start") != (r.Seconds == 0) {
		return reply{"report_failure": "invalid"}
	}
	entry, ok := r.reportEvent()
	if !ok {
		return reply{"report_failure": "invalid"}
	}
	return send(entry)
}

func reportResponse(code float64, body []byte) reply {
	// The SDK uses 520 for transport errors and can default to 200 on
	// malformed responses. Never forward raw messages, URLs or cookies.
	var result struct{ Code *int32 }
	if json.Unmarshal(body, &result) != nil || result.Code == nil {
		if code == 520 {
			return reply{"report_failure": "transport"}
		}
		return reply{"report_failure": "response"}
	}
	if code != 200 || *result.Code != 200 {
		return reply{"report_failure": "service", "code": *result.Code}
	}
	return reply{"reported": true, "code": *result.Code}
}
