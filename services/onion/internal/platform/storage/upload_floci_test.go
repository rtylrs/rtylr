package storage

import (
	"bytes"
	"context"
	"io"
	"os"
	"testing"

	"github.com/google/uuid"

	"github.com/voxire/onion/internal/platform/config"
)

// Runs against the local S3-compatible store from local-env/docker-compose.yml:
// FLOCI_TEST_ENDPOINT=http://localhost:4566 go test ./internal/platform/storage/
func TestUploadRoundTripsAnUnseekableBodyThroughALocalStore(t *testing.T) {
	endpoint := os.Getenv("FLOCI_TEST_ENDPOINT")
	if endpoint == "" {
		t.Skip("FLOCI_TEST_ENDPOINT not set")
	}
	t.Setenv("FLOCI_ENABLED", "true")
	t.Setenv("FLOCI_ENDPOINT", endpoint)
	t.Setenv("FLOCI_BUCKET", "onion-dev")
	t.Setenv("AWS_ACCESS_KEY_ID", "test")
	t.Setenv("AWS_SECRET_ACCESS_KEY", "test")
	originalConfig := config.GlobalConfig
	config.GlobalConfig = nil
	resetDefaultStorageForTest()
	t.Cleanup(func() {
		resetDefaultStorageForTest()
		config.GlobalConfig = originalConfig
	})

	client, err := Default()
	if err != nil {
		t.Fatalf("Default: %v", err)
	}
	payload := append([]byte("%PDF-1.4\n"), bytes.Repeat([]byte("y"), 4096)...)
	body := io.MultiReader(bytes.NewReader(payload[:512]), bytes.NewReader(payload[512:]))
	key := "resumes/test/" + uuid.NewString() + ".pdf"

	if err := client.Upload(context.Background(), key, "application/pdf", body); err != nil {
		t.Fatalf("Upload: %v", err)
	}
	t.Cleanup(func() { _ = client.Delete(context.Background(), key) })

	stored, size, err := client.Download(context.Background(), key)
	if err != nil {
		t.Fatalf("Download: %v", err)
	}
	defer stored.Close()
	got, _ := io.ReadAll(stored)
	if size != int64(len(payload)) || !bytes.Equal(got, payload) {
		t.Fatalf("stored %d bytes (reported %d), want %d", len(got), size, len(payload))
	}
}
