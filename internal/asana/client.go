// Package asana is a minimal REST client for the Asana API 1.0.
package asana

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math/rand/v2"
	"mime/multipart"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"
)

const DefaultBase = "https://app.asana.com/api/1.0"

const (
	pageLimit        = 100
	maxRetries       = 2
	maxWait          = 60 * time.Second
	defaultRetryBase = 200 * time.Millisecond
)

// Error is an Asana API error carrying the HTTP status and first error message.
type Error struct {
	Status  int
	Message string
	Sync    string // set on 412 from the Events API
}

func (e *Error) Error() string { return fmt.Sprintf("asana: %d: %s", e.Status, e.Message) }

// Client talks to Asana with a PAT. Safe for concurrent use.
type Client struct {
	base      string
	token     string
	hc        *http.Client
	retryBase time.Duration
}

// New creates a client against the production API.
func New(token string) *Client { return NewWithBase(token, DefaultBase) }

// NewWithBase creates a client against a custom base URL (tests).
func NewWithBase(token, base string) *Client {
	trimmed := strings.TrimRight(base, "/")
	baseURL, _ := url.Parse(trimmed)
	tr := &http.Transport{
		Proxy:               http.ProxyFromEnvironment,
		MaxIdleConns:        16,
		MaxIdleConnsPerHost: 8,
		IdleConnTimeout:     90 * time.Second,
		TLSHandshakeTimeout: 10 * time.Second,
		ForceAttemptHTTP2:   true,
	}
	checkRedirect := func(req *http.Request, via []*http.Request) error {
		if len(via) >= 10 {
			return errors.New("stopped after 10 redirects")
		}
		if baseURL == nil || !strings.EqualFold(req.URL.Host, baseURL.Host) || !strings.EqualFold(req.URL.Scheme, baseURL.Scheme) {
			req.Header.Del("Authorization")
		}
		return nil
	}
	return &Client{
		base:      trimmed,
		token:     token,
		hc:        &http.Client{Transport: tr, Timeout: 30 * time.Second, CheckRedirect: checkRedirect},
		retryBase: defaultRetryBase,
	}
}

// Envelope is the raw Asana response envelope.
type Envelope struct {
	Data     json.RawMessage `json:"data"`
	NextPage *struct {
		Offset string `json:"offset"`
	} `json:"next_page"`
	Sync    string `json:"sync"`
	HasMore bool   `json:"has_more"`
}

// Do performs a request, handling 429 (Retry-After, up to 2 retries). body is JSON-encoded as {"data": body} when non-nil.
func (c *Client) Do(ctx context.Context, method, path string, q url.Values, body any) (*Envelope, error) {
	u := c.base + path
	if len(q) > 0 {
		u += "?" + q.Encode()
	}
	var payload []byte
	ctype := ""
	if body != nil {
		b, err := json.Marshal(map[string]any{"data": body})
		if err != nil {
			return nil, err
		}
		payload, ctype = b, "application/json"
	}
	return c.do(ctx, method, u, payload, ctype)
}

// Upload posts a multipart/form-data request (POST /attachments: parent + file) and decodes data into out.
func (c *Client) Upload(ctx context.Context, path string, fields map[string]string, fileName string, file []byte, out any) error {
	return c.UploadStream(ctx, path, fields, fileName, func() (io.ReadCloser, error) {
		return io.NopCloser(bytes.NewReader(file)), nil
	}, out)
}

// UploadStream streams a multipart/form-data upload through io.Pipe without buffering the whole file in memory.
// open is called once per attempt (so 429 retries can re-read the file).
func (c *Client) UploadStream(ctx context.Context, path string, fields map[string]string, fileName string, open func() (io.ReadCloser, error), out any) error {
	u := c.base + path
	uploadHC := &http.Client{Transport: c.hc.Transport, Timeout: 5 * time.Minute, CheckRedirect: c.hc.CheckRedirect}
	for attempt := 0; ; attempt++ {
		f, err := open()
		if err != nil {
			return err
		}
		pr, pw := io.Pipe()
		mw := multipart.NewWriter(pw)
		ctype := mw.FormDataContentType()
		done := make(chan struct{})
		go func() {
			defer close(done)
			defer f.Close()
			for k, v := range fields {
				if err := mw.WriteField(k, v); err != nil {
					_ = pw.CloseWithError(err)
					return
				}
			}
			fw, err := mw.CreateFormFile("file", fileName)
			if err != nil {
				_ = pw.CloseWithError(err)
				return
			}
			if _, err := io.Copy(fw, f); err != nil {
				_ = pw.CloseWithError(err)
				return
			}
			_ = pw.CloseWithError(mw.Close())
		}()
		req, err := http.NewRequestWithContext(ctx, http.MethodPost, u, pr)
		if err != nil {
			_ = pr.Close()
			<-done
			return err
		}
		req.Header.Set("Authorization", "Bearer "+c.token)
		req.Header.Set("Accept", "application/json")
		req.Header.Set("User-Agent", "asanad")
		req.Header.Set("Content-Type", ctype)
		resp, err := uploadHC.Do(req)
		_ = pr.Close()
		<-done
		if err != nil {
			return redact(err)
		}
		raw, rerr := io.ReadAll(io.LimitReader(resp.Body, 32<<20))
		resp.Body.Close()
		if rerr != nil {
			return rerr
		}
		if resp.StatusCode == http.StatusTooManyRequests && attempt < maxRetries {
			if err := sleepCtx(ctx, retryAfterDelay(resp.Header.Get("Retry-After"))); err != nil {
				return err
			}
			continue
		}
		if resp.StatusCode < 200 || resp.StatusCode > 299 {
			return parseError(resp.StatusCode, raw)
		}
		if out != nil && len(bytes.TrimSpace(raw)) > 0 {
			var env Envelope
			if err := json.Unmarshal(raw, &env); err != nil {
				return fmt.Errorf("asana: decode response: %w", err)
			}
			if len(env.Data) > 0 {
				return json.Unmarshal(env.Data, out)
			}
		}
		return nil
	}
}

func isTransientStatus(code int) bool {
	return code == http.StatusBadGateway || code == http.StatusServiceUnavailable || code == http.StatusGatewayTimeout
}

// retryAfterDelay parses Retry-After (integer seconds or HTTP-date), adds jitter when > 0, and caps at maxWait.
func retryAfterDelay(header string) time.Duration {
	h := strings.TrimSpace(header)
	wait := time.Second
	if h != "" {
		if s, err := strconv.Atoi(h); err == nil && s >= 0 {
			wait = time.Duration(s) * time.Second
		} else if t, err := http.ParseTime(h); err == nil {
			wait = time.Until(t)
			if wait < 0 {
				wait = 0
			}
		}
	}
	if wait > 0 {
		jitterMax := wait / 5
		if jitterMax < 50*time.Millisecond {
			jitterMax = 50 * time.Millisecond
		}
		if jitterMax > 5*time.Second {
			jitterMax = 5 * time.Second
		}
		wait += time.Duration(rand.Int64N(int64(jitterMax) + 1))
	}
	if wait > maxWait {
		wait = maxWait
	}
	return wait
}

func (c *Client) transientDelay(attempt int) time.Duration {
	base := c.retryBase
	if base <= 0 {
		base = defaultRetryBase
	}
	wait := base << attempt
	if jitterMax := wait / 4; jitterMax > 0 {
		wait += time.Duration(rand.Int64N(int64(jitterMax) + 1))
	}
	if wait > maxWait {
		wait = maxWait
	}
	return wait
}

func sleepCtx(ctx context.Context, d time.Duration) error {
	if d <= 0 {
		return ctx.Err()
	}
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-t.C:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (c *Client) do(ctx context.Context, method, u string, payload []byte, ctype string) (*Envelope, error) {
	for attempt := 0; ; attempt++ {
		var rd io.Reader
		if payload != nil {
			rd = bytes.NewReader(payload)
		}
		req, err := http.NewRequestWithContext(ctx, method, u, rd)
		if err != nil {
			return nil, err
		}
		req.Header.Set("Authorization", "Bearer "+c.token)
		req.Header.Set("Accept", "application/json")
		req.Header.Set("User-Agent", "asanad")
		if ctype != "" {
			req.Header.Set("Content-Type", ctype)
		}
		resp, err := c.hc.Do(req)
		if err != nil {
			if method == http.MethodGet && attempt < maxRetries && ctx.Err() == nil {
				if serr := sleepCtx(ctx, c.transientDelay(attempt)); serr != nil {
					return nil, serr
				}
				continue
			}
			return nil, redact(err)
		}
		raw, rerr := io.ReadAll(io.LimitReader(resp.Body, 32<<20))
		resp.Body.Close()
		if rerr != nil {
			if method == http.MethodGet && attempt < maxRetries && ctx.Err() == nil {
				if serr := sleepCtx(ctx, c.transientDelay(attempt)); serr != nil {
					return nil, serr
				}
				continue
			}
			return nil, rerr
		}
		if resp.StatusCode == http.StatusTooManyRequests && attempt < maxRetries {
			if err := sleepCtx(ctx, retryAfterDelay(resp.Header.Get("Retry-After"))); err != nil {
				return nil, err
			}
			continue
		}
		if method == http.MethodGet && isTransientStatus(resp.StatusCode) && attempt < maxRetries {
			wait := c.transientDelay(attempt)
			if resp.StatusCode == http.StatusServiceUnavailable && strings.TrimSpace(resp.Header.Get("Retry-After")) != "" {
				wait = retryAfterDelay(resp.Header.Get("Retry-After"))
			}
			if err := sleepCtx(ctx, wait); err != nil {
				return nil, err
			}
			continue
		}
		if resp.StatusCode < 200 || resp.StatusCode > 299 {
			return nil, parseError(resp.StatusCode, raw)
		}
		var env Envelope
		if len(bytes.TrimSpace(raw)) > 0 {
			if err := json.Unmarshal(raw, &env); err != nil {
				return nil, fmt.Errorf("asana: decode response: %w", err)
			}
		}
		return &env, nil
	}
}

// redact strips the URL (which may carry opaque offsets) from transport errors.
func redact(err error) error {
	if ue, ok := err.(*url.Error); ok {
		return fmt.Errorf("asana: %s: %w", ue.Op, ue.Err)
	}
	return err
}

func parseError(status int, raw []byte) error {
	var b struct {
		Errors []struct {
			Message string `json:"message"`
		} `json:"errors"`
		Sync string `json:"sync"`
	}
	_ = json.Unmarshal(raw, &b)
	msg := http.StatusText(status)
	if len(b.Errors) > 0 && b.Errors[0].Message != "" {
		msg = b.Errors[0].Message
	}
	return &Error{Status: status, Message: msg, Sync: b.Sync}
}

// Get decodes the "data" of a single-object GET into out.
func (c *Client) Get(ctx context.Context, path string, q url.Values, out any) error {
	return c.send(ctx, http.MethodGet, path, q, nil, out)
}

// Post sends {"data": body} and decodes the response data into out (out may be nil).
func (c *Client) Post(ctx context.Context, path string, q url.Values, body, out any) error {
	return c.send(ctx, http.MethodPost, path, q, body, out)
}

// Put sends {"data": body} and decodes the response data into out (out may be nil).
func (c *Client) Put(ctx context.Context, path string, q url.Values, body, out any) error {
	return c.send(ctx, http.MethodPut, path, q, body, out)
}

func (c *Client) send(ctx context.Context, method, path string, q url.Values, body, out any) error {
	env, err := c.Do(ctx, method, path, q, body)
	if err != nil {
		return err
	}
	if out == nil || len(env.Data) == 0 {
		return nil
	}
	return json.Unmarshal(env.Data, out)
}

// GetAll follows next_page.offset (limit=100) and returns at most max items (max<=0 means no cap).
func GetAll[T any](ctx context.Context, c *Client, path string, q url.Values, max int) ([]T, error) {
	qq := url.Values{}
	for k, v := range q {
		qq[k] = v
	}
	out := []T{}
	for {
		limit := pageLimit
		if max > 0 && max-len(out) < limit {
			limit = max - len(out)
		}
		qq.Set("limit", strconv.Itoa(limit))
		env, err := c.Do(ctx, http.MethodGet, path, qq, nil)
		if err != nil {
			return nil, err
		}
		var page []T
		if err := json.Unmarshal(env.Data, &page); err != nil {
			return nil, fmt.Errorf("asana: decode page: %w", err)
		}
		out = append(out, page...)
		if max > 0 && len(out) >= max {
			return out[:max], nil
		}
		if env.NextPage == nil || env.NextPage.Offset == "" {
			return out, nil
		}
		qq.Set("offset", env.NextPage.Offset)
	}
}
