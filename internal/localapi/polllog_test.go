package localapi

import (
	"errors"
	"fmt"
	"strings"
	"testing"
	"time"
)

// 인터넷이 오래 끊겨도 폴링 실패 로그가 틱마다 쌓이지 않는다: 처음·원인이 바뀔 때·10분마다만 쓰고, 복구는 한 번 쓴다.
func TestPollLogLimiterBoundsOutageLogging(t *testing.T) {
	now := time.Unix(1_700_000_000, 0)
	var lines []string
	l := &pollLogLimiter{
		now:  func() time.Time { return now },
		logf: func(f string, a ...any) { lines = append(lines, fmt.Sprintf(f, a...)) },
	}
	down := errors.New("dial tcp: i/o timeout")
	const what = "poll events (project:1)"

	// 하루(15초 간격 5760번) 동안 같은 이유로 실패
	for i := 0; i < 5760; i++ {
		l.fail(what, down)
		now = now.Add(15 * time.Second)
	}
	if n := len(lines); n < 100 || n > 150 {
		t.Fatalf("a day of identical failures wrote %d lines, want about 144 (one per 10 minutes)", n)
	}
	if lines[0] != "asanad: "+what+": dial tcp: i/o timeout" {
		t.Fatalf("first failure must be logged as is, got %q", lines[0])
	}
	if !strings.Contains(lines[1], "(39 more failures since the last line)") {
		t.Fatalf("repeat line must carry the suppressed count, got %q", lines[1])
	}

	// 원인이 바뀌면 10분을 기다리지 않고 쓴다(단, 1분에 한 번까지만)
	lines = nil
	now = now.Add(2 * time.Minute)
	l.fail(what, errors.New("lookup app.asana.com: no such host"))
	if len(lines) != 1 || !strings.Contains(lines[0], "no such host") {
		t.Fatalf("a new cause must be logged, got %q", lines)
	}
	for i := 0; i < 3; i++ { // 두 원인이 번갈아 나와도 1분 안에는 다시 쓰지 않는다
		now = now.Add(15 * time.Second)
		l.fail(what, down)
	}
	if len(lines) != 1 {
		t.Fatalf("alternating causes within a minute must not defeat the limit, got %q", lines)
	}

	// 복구는 한 번만, 실패 횟수와 함께
	lines = nil
	l.ok(what)
	l.ok(what)
	if len(lines) != 1 || lines[0] != "asanad: "+what+": recovered after 5764 failures" {
		t.Fatalf("recovery must be logged once with the failure count, got %q", lines)
	}
	// 실패한 적 없는 대상의 성공은 아무것도 쓰지 않는다
	l.ok("poll workspace")
	if len(lines) != 1 {
		t.Fatalf("a success without a prior failure must stay silent, got %q", lines)
	}
	// 복구 뒤 다시 실패하면 바로 쓴다
	l.fail(what, down)
	if len(lines) != 2 {
		t.Fatalf("a failure after recovery must be logged at once, got %q", lines)
	}
}
