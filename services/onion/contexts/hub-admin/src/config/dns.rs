use std::net::IpAddr;
use std::time::Duration;

use rand::RngCore;
use subtle::ConstantTimeEq;
use tokio::net::UdpSocket;

fn resolvers() -> Vec<IpAddr> {
    let mut out = Vec::new();
    if let Ok(contents) = std::fs::read_to_string("/etc/resolv.conf") {
        for line in contents.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("nameserver") {
                if let Ok(address) = rest.trim().parse::<IpAddr>() {
                    if !out.contains(&address) {
                        out.push(address);
                    }
                }
            }
        }
    }
    if out.is_empty() {
        out.push(IpAddr::V4(std::net::Ipv4Addr::new(1, 1, 1, 1)));
        out.push(IpAddr::V4(std::net::Ipv4Addr::new(8, 8, 8, 8)));
    }
    out
}

fn encode_name(name: &str, out: &mut Vec<u8>) -> Result<(), String> {
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err("invalid DNS name".into());
        }
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    Ok(())
}

fn skip_name(data: &[u8], position: &mut usize) -> Result<(), String> {
    loop {
        if *position >= data.len() {
            return Err("truncated DNS name".into());
        }
        let length = data[*position];
        if length & 0xC0 == 0xC0 {
            *position += 2;
            if *position > data.len() {
                return Err("truncated DNS pointer".into());
            }
            return Ok(());
        }
        if length == 0 {
            *position += 1;
            return Ok(());
        }
        *position += 1 + usize::from(length);
        if *position > data.len() {
            return Err("truncated DNS label".into());
        }
    }
}

fn parse_txt_response(data: &[u8], expected_id: u16) -> Result<Vec<String>, String> {
    if data.len() < 12 {
        return Err("short DNS response".into());
    }
    let id = u16::from_be_bytes([data[0], data[1]]);
    if id != expected_id {
        return Err("DNS response id mismatch".into());
    }
    let flags = u16::from_be_bytes([data[2], data[3]]);
    if flags & 0x8000 == 0 {
        return Err("DNS response was not a reply".into());
    }
    let rcode = flags & 0x000F;
    if rcode != 0 {
        return Err(format!("DNS lookup failed with status {rcode}"));
    }
    let qdcount = u16::from_be_bytes([data[4], data[5]]);
    let ancount = u16::from_be_bytes([data[6], data[7]]);
    let mut position = 12usize;
    for _ in 0..qdcount {
        skip_name(data, &mut position)?;
        if position + 4 > data.len() {
            return Err("truncated DNS question".into());
        }
        position += 4;
    }
    let mut records = Vec::new();
    for _ in 0..ancount {
        skip_name(data, &mut position)?;
        if position + 10 > data.len() {
            return Err("truncated DNS answer".into());
        }
        let rtype = u16::from_be_bytes([data[position], data[position + 1]]);
        let rdlength = u16::from_be_bytes([data[position + 8], data[position + 9]]) as usize;
        position += 10;
        if position + rdlength > data.len() {
            return Err("truncated DNS rdata".into());
        }
        if rtype == 16 {
            let rdata = &data[position..position + rdlength];
            let mut cursor = 0usize;
            let mut text = Vec::new();
            while cursor < rdata.len() {
                let length = usize::from(rdata[cursor]);
                cursor += 1;
                if cursor + length > rdata.len() {
                    return Err("truncated DNS TXT record".into());
                }
                text.extend_from_slice(&rdata[cursor..cursor + length]);
                cursor += length;
            }
            records.push(String::from_utf8_lossy(&text).into_owned());
        }
        position += rdlength;
    }
    Ok(records)
}

pub async fn lookup_txt(name: &str) -> Result<Vec<String>, String> {
    let mut query = Vec::new();
    let mut id_bytes = [0u8; 2];
    rand::rngs::OsRng.fill_bytes(&mut id_bytes);
    let id = u16::from_be_bytes(id_bytes);
    query.extend_from_slice(&id_bytes);
    query.extend_from_slice(&[0x01, 0x00]);
    query.extend_from_slice(&1u16.to_be_bytes());
    query.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    encode_name(name, &mut query)?;
    query.extend_from_slice(&16u16.to_be_bytes());
    query.extend_from_slice(&1u16.to_be_bytes());

    let mut last_error = String::from("DNS lookup failed");
    for resolver in resolvers() {
        let bind_address = match resolver {
            IpAddr::V4(_) => "0.0.0.0:0",
            IpAddr::V6(_) => "[::]:0",
        };
        let target = match resolver {
            IpAddr::V4(_) => format!("{resolver}:53"),
            IpAddr::V6(_) => format!("[{resolver}]:53"),
        };
        let Ok(socket) = UdpSocket::bind(bind_address).await else {
            last_error = "DNS socket could not be opened".into();
            continue;
        };
        if let Err(error) = socket.connect(target.as_str()).await {
            last_error = error.to_string();
            continue;
        }
        if let Err(error) = socket.send(&query).await {
            last_error = error.to_string();
            continue;
        }
        let mut buffer = vec![0u8; 4096];
        match tokio::time::timeout(Duration::from_secs(3), socket.recv(&mut buffer)).await {
            Ok(Ok(length)) => match parse_txt_response(&buffer[..length], id) {
                Ok(records) => return Ok(records),
                Err(error) => last_error = error,
            },
            Ok(Err(error)) => last_error = error.to_string(),
            Err(_) => last_error = "DNS lookup timed out".into(),
        }
    }
    Err(last_error)
}

pub async fn challenge_matches(domain: &str, token: &str) -> bool {
    let Ok(records) = lookup_txt(&format!("_rtylr-challenge.{domain}")).await else {
        return false;
    };
    for record in records {
        let candidate = record.trim().trim_matches('"');
        if bool::from(candidate.as_bytes().ct_eq(token.as_bytes())) {
            return true;
        }
    }
    false
}
