package webpush

import (
	"crypto/ecdh"
	"crypto/rand"
	"encoding/base64"
	"errors"
	"testing"
)

func browserKeys(t *testing.T) (string, string) {
	t.Helper()
	key, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	secret := make([]byte, 16)
	if _, err := rand.Read(secret); err != nil {
		t.Fatal(err)
	}
	return base64.RawURLEncoding.EncodeToString(key.PublicKey().Bytes()), base64.RawURLEncoding.EncodeToString(secret)
}

func TestValidateSubscription(t *testing.T) {
	p256dh, auth := browserKeys(t)
	ok := []string{
		"https://fcm.googleapis.com/fcm/send/abc",
		"https://updates.push.services.mozilla.com/wpush/v2/abc",
		"https://wns2-par02p.notify.windows.com/w/?token=abc",
		"https://web.push.apple.com/abc",
	}
	for _, endpoint := range ok {
		if err := ValidateSubscription(Subscription{Endpoint: endpoint, P256dh: p256dh, Auth: auth}); err != nil {
			t.Errorf("%s: %v", endpoint, err)
		}
	}
	bad := map[string]Subscription{
		"plain http":        {Endpoint: "http://fcm.googleapis.com/x", P256dh: p256dh, Auth: auth},
		"another host":      {Endpoint: "https://evil.example.com/fcm.googleapis.com", P256dh: p256dh, Auth: auth},
		"lookalike host":    {Endpoint: "https://fcm.googleapis.com.evil.example/x", P256dh: p256dh, Auth: auth},
		"internal address":  {Endpoint: "https://169.254.169.254/latest", P256dh: p256dh, Auth: auth},
		"credentials":       {Endpoint: "https://user:pw@fcm.googleapis.com/x", P256dh: p256dh, Auth: auth},
		"port":              {Endpoint: "https://fcm.googleapis.com:8443/x", P256dh: p256dh, Auth: auth},
		"short key":         {Endpoint: "https://fcm.googleapis.com/x", P256dh: "AAAA", Auth: auth},
		"short auth secret": {Endpoint: "https://fcm.googleapis.com/x", P256dh: p256dh, Auth: "AAAA"},
	}
	for name, sub := range bad {
		if err := ValidateSubscription(sub); !errors.Is(err, ErrInvalidSubscription) {
			t.Errorf("%s: got %v, want ErrInvalidSubscription", name, err)
		}
	}
}

func TestFromEnvIsOffWithoutKeys(t *testing.T) {
	t.Setenv("WEB_PUSH_VAPID_PUBLIC_KEY", "")
	t.Setenv("WEB_PUSH_VAPID_PRIVATE_KEY", "")
	sender, err := FromEnv()
	if sender != nil || err != nil {
		t.Fatalf("FromEnv() = %v, %v; want push off", sender, err)
	}
	t.Setenv("WEB_PUSH_VAPID_PUBLIC_KEY", "not-a-key")
	if _, err := FromEnv(); err == nil {
		t.Error("a broken key pair was accepted")
	}
}
