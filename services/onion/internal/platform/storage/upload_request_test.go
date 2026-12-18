package storage

import (
	"bytes"
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/credentials"
	"github.com/aws/aws-sdk-go-v2/service/s3"
)

type capturedPut struct {
	header        http.Header
	contentLength int64
	body          []byte
}

// newCapturingClient points the real SDK at a TLS test server, as production
// talks to its store over TLS, and records every PUT the SDK sends.
func newCapturingClient(t *testing.T) (*Client, func() []capturedPut) {
	t.Helper()
	var mu sync.Mutex
	var puts []capturedPut
	srv := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		mu.Lock()
		puts = append(puts, capturedPut{header: r.Header.Clone(), contentLength: r.ContentLength, body: body})
		mu.Unlock()
		w.WriteHeader(http.StatusOK)
	}))
	t.Cleanup(srv.Close)

	s3Client := s3.New(s3.Options{
		Region:       "eu-west-1",
		BaseEndpoint: aws.String(srv.URL),
		UsePathStyle: true,
		HTTPClient:   srv.Client(),
		Credentials:  credentials.NewStaticCredentialsProvider("test", "test", ""),
	})
	return &Client{s3: s3Client, bucket: "bucket"}, func() []capturedPut {
		mu.Lock()
		defer mu.Unlock()
		return append([]capturedPut(nil), puts...)
	}
}

func TestUploadSendsAPlainBodyWithAKnownLengthForAnUnseekableReader(t *testing.T) {
	client, captured := newCapturingClient(t)
	payload := append([]byte("%PDF-1.4\n"), bytes.Repeat([]byte("x"), 2048)...)
	// The resume handler sniffs the first bytes and stitches them back on,
	// which hides the file's Seek method from the SDK.
	body := io.MultiReader(bytes.NewReader(payload[:512]), bytes.NewReader(payload[512:]))

	if err := client.Upload(context.Background(), "resumes/a.pdf", "application/pdf", body); err != nil {
		t.Fatalf("Upload: %v", err)
	}
	puts := captured()
	if len(puts) != 1 {
		t.Fatalf("PUT requests = %d, want 1", len(puts))
	}
	put := puts[0]
	if put.contentLength != int64(len(payload)) {
		t.Fatalf("Content-Length = %d, want %d", put.contentLength, len(payload))
	}
	if enc := put.header.Get("Content-Encoding"); strings.Contains(enc, "aws-chunked") {
		t.Fatalf("Content-Encoding = %q, want a plain body", enc)
	}
	if sha := put.header.Get("X-Amz-Content-Sha256"); strings.HasPrefix(sha, "STREAMING-") {
		t.Fatalf("X-Amz-Content-Sha256 = %q, want a non-streaming payload", sha)
	}
	if !bytes.Equal(put.body, payload) {
		t.Fatalf("stored %d bytes, want the original %d", len(put.body), len(payload))
	}
}

func TestUploadSendsWhatRemainsOfAPartlyReadSeekableBody(t *testing.T) {
	client, captured := newCapturingClient(t)
	body := bytes.NewReader([]byte("skipthis-keep-the-rest"))
	if _, err := body.Seek(int64(len("skipthis-")), io.SeekStart); err != nil {
		t.Fatal(err)
	}

	if err := client.Upload(context.Background(), "originals/a.png", "image/png", body); err != nil {
		t.Fatalf("Upload: %v", err)
	}
	puts := captured()
	if len(puts) != 1 || puts[0].contentLength != int64(len("keep-the-rest")) || string(puts[0].body) != "keep-the-rest" {
		t.Fatalf("sent %+v, want only the unread bytes", puts)
	}
}
