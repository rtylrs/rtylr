use std::{io, path::Path, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    time::timeout,
};

/// Arguments must come from the CDN's validated command builder. Input and
/// output files live on the volume shared with the engine.
pub async fn run(socket: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let payload = args.join("\0");
    if payload.is_empty() || payload.len() > 65536 || args.iter().any(|s| s.contains('\0')) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid media command",
        ));
    }
    timeout(Duration::from_secs(55), async {
        let mut stream = UnixStream::connect(socket).await?;
        stream.write_u32_le(payload.len() as u32).await?;
        stream.write_all(payload.as_bytes()).await?;
        let status = stream.read_u32_le().await?;
        let len = stream.read_u32_le().await?;
        if status != 0 {
            return Err(io::Error::other(format!(
                "media-engine failed with status {status}"
            )));
        }
        if len > 4 << 20 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "oversized media response",
            ));
        }
        let mut result = vec![0; len as usize];
        stream.read_exact(&mut result).await?;
        Ok(result)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an isolated media-engine sidecar"]
    async fn transform_and_inspect() {
        let dir = std::env::var("TEST_MEDIA_DIR").unwrap();
        let socket = Path::new(&dir).join("engine.sock");
        let input = format!("{dir}/input.ppm");
        let output = format!("{dir}/output.png");
        std::fs::write(&input, b"P6\n1 1\n255\n\xff\x00\x00").unwrap();
        run(
            &socket,
            &[
                "transform",
                "--input",
                &input,
                "--output",
                &output,
                "--chain",
                "e_grayscale",
                "--format",
                "png",
            ],
        )
        .await
        .unwrap();
        assert!(std::fs::read(&output)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n"));
        let info = run(&socket, &["info", "--input", &output]).await.unwrap();
        assert!(!info.is_empty());
        assert!(run(&socket, &["info", "--input", "missing"]).await.is_err());
    }
}
