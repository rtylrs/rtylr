use onion_pos_sessions::infrastructure::{repair_legacy_history, MAX_MANIFEST_BYTES};
use std::{fs::File, io::Read, path::Path};

const USAGE: &str = "Usage: repair-close-history --business-id ID --manifest PATH";

fn read_manifest(path: &Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| format!("cannot open manifest: {e}"))?;
    let metadata = file
        .metadata()
        .map_err(|e| format!("cannot inspect manifest: {e}"))?;
    if !metadata.is_file()
        || !metadata.permissions().readonly()
        || metadata.len() > MAX_MANIFEST_BYTES as u64
    {
        return Err("expected a read-only, size-limited manifest file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read manifest: {e}"))?;
    Ok(bytes)
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [business_flag, id, manifest_flag, path] = args.as_slice() else {
        return Err(USAGE.into());
    };
    if business_flag != "--business-id" || manifest_flag != "--manifest" {
        return Err(USAGE.into());
    }
    let business = id
        .to_str()
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|id| *id > 0)
        .ok_or(USAGE)?;
    let bytes = read_manifest(Path::new(path))?;
    let inserted = repair_legacy_history(business, &bytes).await?;
    println!("Verified closed drawer history for business {business}. Inserted {inserted} events.");
    Ok(())
}
