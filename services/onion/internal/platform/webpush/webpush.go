// Package webpush sends Web Push messages signed with the server's VAPID key
// pair, and checks browser subscriptions before anything is stored. The pager
// and notifications modules share it.
package webpush

import (
	"context"
	"encoding/base64"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"strings"
	"time"

	webpush "github.com/SherClockHolmes/webpush-go"
)

var (
	// ErrInvalidSubscription is a subscription that is not on a known push
	// service or lacks the keys the payload is encrypted with.
	ErrInvalidSubscription = errors.New("web push subscription is invalid")
	// ErrGone is a push service saying the subscription no longer exists.
	ErrGone = errors.New("web push subscription is gone")
)

// Subscription is what a browser reports when it subscribes.
type Subscription struct {
	Endpoint string
	P256dh   string
	Auth     string
}

// Urgency of a push, as the push services understand it.
type Urgency = webpush.Urgency

const (
	UrgencyNormal = webpush.UrgencyNormal
	UrgencyHigh   = webpush.UrgencyHigh
)

// Message is one push.
type Message struct {
	Payload []byte
	// Topic replaces an undelivered push with the same topic.
	Topic   string
	TTL     time.Duration
	Urgency Urgency
}

// Sender sends pushes signed with one VAPID key pair.
type Sender struct {
	publicKey  string
	privateKey string
	subject    string
	client     *http.Client
}

// DefaultSubject is who the push services can contact about our pushes when
// WEB_PUSH_SUBJECT is unset.
const DefaultSubject = "mailto:info@voxire.com"

// FromEnv builds the sender from WEB_PUSH_VAPID_PUBLIC_KEY,
// WEB_PUSH_VAPID_PRIVATE_KEY and WEB_PUSH_SUBJECT. Both keys unset returns
// nil and no error: push is simply off.
func FromEnv() (*Sender, error) {
	publicKey := strings.TrimSpace(os.Getenv("WEB_PUSH_VAPID_PUBLIC_KEY"))
	privateKey := strings.TrimSpace(os.Getenv("WEB_PUSH_VAPID_PRIVATE_KEY"))
	if publicKey == "" && privateKey == "" {
		return nil, nil
	}
	subject := strings.TrimSpace(os.Getenv("WEB_PUSH_SUBJECT"))
	if subject == "" {
		subject = DefaultSubject
	}
	return NewSender(publicKey, privateKey, subject)
}

// NewSender checks the VAPID key pair: a P-256 public key and private scalar
// in URL-safe base64, as `npx web-push generate-vapid-keys` prints them.
// subject is a mailto: address or https: URL the push services can reach the
// sender at.
func NewSender(publicKey, privateKey, subject string) (*Sender, error) {
	public, err := decodeKey(publicKey)
	if err != nil || len(public) != 65 || public[0] != 4 {
		return nil, errors.New("the VAPID public key must be a URL-safe base64 uncompressed P-256 point")
	}
	private, err := decodeKey(privateKey)
	if err != nil || len(private) != 32 {
		return nil, errors.New("the VAPID private key must be a URL-safe base64 32 byte P-256 scalar")
	}
	// The library puts mailto: in front of anything that is not an https: URL.
	subject = strings.TrimPrefix(strings.TrimSpace(subject), "mailto:")
	if subject == "" {
		return nil, errors.New("the VAPID subject is empty")
	}
	return &Sender{
		publicKey:  base64.RawURLEncoding.EncodeToString(public),
		privateKey: base64.RawURLEncoding.EncodeToString(private),
		subject:    subject,
		client: &http.Client{
			Timeout: 10 * time.Second,
			// Endpoints are checked against the known push services when they
			// are stored; a redirect must not lead anywhere else.
			CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
		},
	}, nil
}

// PublicKey is what browsers subscribe with.
func (s *Sender) PublicKey() string { return s.publicKey }

// Send delivers one encrypted payload. A push service answering 404 or 410
// has dropped the subscription, reported as ErrGone.
func (s *Sender) Send(ctx context.Context, sub Subscription, msg Message) error {
	urgency := msg.Urgency
	if urgency == "" {
		urgency = UrgencyNormal
	}
	resp, err := webpush.SendNotificationWithContext(ctx, msg.Payload, &webpush.Subscription{
		Endpoint: sub.Endpoint,
		Keys:     webpush.Keys{P256dh: sub.P256dh, Auth: sub.Auth},
	}, &webpush.Options{
		HTTPClient:      s.client,
		Subscriber:      s.subject,
		VAPIDPublicKey:  s.publicKey,
		VAPIDPrivateKey: s.privateKey,
		TTL:             int(msg.TTL.Seconds()),
		Urgency:         urgency,
		Topic:           msg.Topic,
	})
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	_, _ = io.Copy(io.Discard, io.LimitReader(resp.Body, 64<<10))
	switch {
	case resp.StatusCode == http.StatusNotFound || resp.StatusCode == http.StatusGone:
		return ErrGone
	case resp.StatusCode >= 200 && resp.StatusCode < 300:
		return nil
	default:
		return fmt.Errorf("push service answered %d", resp.StatusCode)
	}
}

// serviceHosts are the push services browsers subscribe through. The server
// POSTs to a subscription's endpoint, so any other host is refused rather
// than letting a caller aim the server at an arbitrary URL. A leading dot
// matches any subdomain.
var serviceHosts = []string{
	"fcm.googleapis.com",         // Chrome, Samsung Internet and other Chromium browsers
	".push.services.mozilla.com", // Firefox
	".notify.windows.com",        // Edge on Windows
	"web.push.apple.com",         // Safari on macOS, installed web apps on iOS
}

// ValidateSubscription checks a subscription as the browser reported it: an
// endpoint on a known push service and the two keys the payload is
// encrypted with.
func ValidateSubscription(sub Subscription) error {
	if len(sub.Endpoint) > 1024 {
		return ErrInvalidSubscription
	}
	u, err := url.Parse(sub.Endpoint)
	if err != nil || u.Scheme != "https" || u.User != nil || u.Port() != "" || !knownHost(u.Hostname()) {
		return ErrInvalidSubscription
	}
	if key, err := decodeKey(sub.P256dh); err != nil || len(key) != 65 || key[0] != 4 {
		return ErrInvalidSubscription
	}
	if secret, err := decodeKey(sub.Auth); err != nil || len(secret) != 16 {
		return ErrInvalidSubscription
	}
	return nil
}

func knownHost(host string) bool {
	host = strings.ToLower(host)
	for _, known := range serviceHosts {
		if host == known || strings.HasPrefix(known, ".") && strings.HasSuffix(host, known) {
			return true
		}
	}
	return false
}

// decodeKey reads a key in the URL-safe base64 browsers use, with or without
// padding.
func decodeKey(value string) ([]byte, error) {
	return base64.RawURLEncoding.DecodeString(strings.TrimRight(strings.TrimSpace(value), "="))
}
