use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::sync::LazyLock;

use flate2::read::ZlibDecoder;
use futures_util::TryStreamExt;
use regex::Regex;
use sqlx::MySqlPool;

use crate::application::Service;
use crate::domain::*;
use crate::infrastructure::Repository;

const CV_PROCESSING_BATCH_SIZE: i32 = 25;
const MAX_CV_EXTRACTION_BYTES: usize = 10 << 20;
const MAX_CV_STORED_TEXT_BYTES: usize = 128 << 10;
const MAX_CV_EXTRACTED_TEXT_BYTES: usize = 1 << 20;
const MAX_CV_EXTRACTED_XML_BYTES: usize = 4 << 20;
const MAX_CV_EXTRACTED_PDF_PAGES: usize = 500;
const MAX_CV_SUMMARY_RUNES: usize = 700;

static WHITESPACE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").expect("valid whitespace regex"));
static YEARS_EXPERIENCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d{1,2})\+?\s*(?:years?|yrs?|yoe)").expect("valid years regex")
});
static SALARY_SIGNAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:usd|\$)\s?[\d,]+|[\d,]+\s?(?:usd|dollars?)").expect("valid salary regex")
});

type KeywordGroup = (&'static str, &'static [&'static str]);

const SKILL_KEYWORDS: &[KeywordGroup] = &[
    ("Excel", &["excel", "spreadsheet"]),
    (
        "Sales",
        &["sales", "business development", "account executive"],
    ),
    (
        "Customer support",
        &[
            "customer support",
            "customer success",
            "call center",
            "client support",
        ],
    ),
    (
        "Operations",
        &[
            "operations",
            "process improvement",
            "workflow",
            "scheduling",
        ],
    ),
    (
        "HR",
        &[
            "human resources",
            "hr",
            "recruiting",
            "recruitment",
            "talent acquisition",
        ],
    ),
    (
        "Finance",
        &[
            "finance",
            "accounting",
            "bookkeeping",
            "payroll",
            "budgeting",
        ],
    ),
    (
        "Marketing",
        &["marketing", "campaign", "seo", "content", "social media"],
    ),
    (
        "Project management",
        &["project management", "scrum", "agile", "pmp"],
    ),
    (
        "Data analysis",
        &[
            "data analysis",
            "analytics",
            "reporting",
            "dashboard",
            "sql",
        ],
    ),
    ("SQL", &["sql", "postgresql", "mysql"]),
    ("Python", &["python"]),
    (
        "JavaScript",
        &["javascript", "typescript", "react", "node.js", "nodejs"],
    ),
    ("Design", &["figma", "ux", "ui design", "graphic design"]),
    (
        "Supply chain",
        &["supply chain", "logistics", "procurement", "inventory"],
    ),
    (
        "Healthcare operations",
        &[
            "patient",
            "clinic",
            "medical",
            "healthcare",
            "insurance coordination",
        ],
    ),
];

const FUNCTION_KEYWORDS: &[KeywordGroup] = &[
    (
        "Operations",
        &["operations", "scheduling", "workflow", "process"],
    ),
    (
        "Sales",
        &[
            "sales",
            "pipeline",
            "account management",
            "business development",
        ],
    ),
    (
        "Customer Support",
        &["customer support", "customer success", "client support"],
    ),
    ("Finance", &["finance", "accounting", "payroll", "budget"]),
    (
        "HR",
        &["human resources", "recruiting", "talent acquisition"],
    ),
    ("Marketing", &["marketing", "campaign", "content", "seo"]),
    ("Product", &["product manager", "product owner", "roadmap"]),
    ("Design", &["designer", "figma", "ux", "ui"]),
    (
        "Engineering",
        &["engineer", "developer", "software", "backend", "frontend"],
    ),
    (
        "Data",
        &["data", "analytics", "business intelligence", "sql"],
    ),
    (
        "Healthcare",
        &["clinic", "patient", "medical", "healthcare"],
    ),
    ("Retail", &["retail", "store", "merchandising"]),
    (
        "Logistics",
        &["logistics", "supply chain", "warehouse", "inventory"],
    ),
];

const INDUSTRY_KEYWORDS: &[KeywordGroup] = &[
    (
        "Healthcare",
        &["healthcare", "clinic", "hospital", "patient", "medical"],
    ),
    ("Retail", &["retail", "store", "merchandising", "pos"]),
    ("SaaS", &["saas", "software as a service"]),
    (
        "Hospitality",
        &["hotel", "restaurant", "hospitality", "f&b"],
    ),
    ("Finance", &["bank", "fintech", "finance", "accounting"]),
    (
        "Education",
        &["school", "university", "education", "training"],
    ),
    (
        "Logistics",
        &["logistics", "supply chain", "freight", "warehouse"],
    ),
    (
        "E-commerce",
        &["e-commerce", "ecommerce", "shopify", "online store"],
    ),
    ("Real estate", &["real estate", "property", "brokerage"]),
];

const ROLE_KEYWORDS: &[KeywordGroup] = &[
    (
        "Operations Manager",
        &["operations manager", "operation manager"],
    ),
    ("Sales Manager", &["sales manager", "account manager"]),
    (
        "Customer Support Specialist",
        &[
            "customer support specialist",
            "support specialist",
            "customer service representative",
        ],
    ),
    (
        "HR Specialist",
        &["hr specialist", "recruiter", "talent acquisition"],
    ),
    (
        "Finance Manager",
        &["finance manager", "accountant", "controller"],
    ),
    ("Project Manager", &["project manager", "program manager"]),
    ("Product Manager", &["product manager", "product owner"]),
    ("Designer", &["designer", "ux designer", "ui designer"]),
    (
        "Engineer",
        &[
            "software engineer",
            "developer",
            "backend engineer",
            "frontend engineer",
        ],
    ),
    (
        "Data Analyst",
        &["data analyst", "business analyst", "bi analyst"],
    ),
];

const EDUCATION_KEYWORDS: &[KeywordGroup] = &[
    (
        "Bachelor's degree",
        &["bachelor", "b.a.", "b.s.", "bsc", "ba "],
    ),
    ("Master's degree", &["master", "m.a.", "m.s.", "msc", "mba"]),
    ("MBA", &["mba"]),
    (
        "Computer science",
        &["computer science", "software engineering"],
    ),
    (
        "Business",
        &["business administration", "management", "commerce"],
    ),
    ("Finance", &["finance", "accounting", "economics"]),
];

const LANGUAGE_KEYWORDS: &[KeywordGroup] = &[
    ("English", &["english"]),
    ("Arabic", &["arabic"]),
    ("French", &["french"]),
    ("Spanish", &["spanish"]),
    ("German", &["german"]),
];

const CERTIFICATION_KEYWORDS: &[KeywordGroup] = &[
    ("PMP", &["pmp", "project management professional"]),
    ("CPA", &["cpa"]),
    ("CFA", &["cfa"]),
    ("SHRM", &["shrm"]),
    ("AWS", &["aws certified", "amazon web services"]),
    ("Scrum", &["scrum master", "csm"]),
    ("Google Analytics", &["google analytics"]),
];

const LOCATION_KEYWORDS: &[KeywordGroup] = &[
    ("Beirut", &["beirut"]),
    ("Lebanon", &["lebanon", "lebanese"]),
    ("Dubai", &["dubai"]),
    ("UAE", &["uae", "united arab emirates"]),
    ("Riyadh", &["riyadh"]),
    ("Saudi Arabia", &["saudi", "ksa"]),
    ("Qatar", &["qatar", "doha"]),
    ("GCC", &["gcc", "gulf"]),
    ("MENA", &["mena", "middle east"]),
    ("Remote", &["remote"]),
    ("Europe", &["europe", "eu"]),
];

static KEYWORD_PATTERNS: LazyLock<HashMap<String, Regex>> = LazyLock::new(|| {
    let mut patterns = HashMap::new();
    for group in [
        SKILL_KEYWORDS,
        FUNCTION_KEYWORDS,
        INDUSTRY_KEYWORDS,
        ROLE_KEYWORDS,
        EDUCATION_KEYWORDS,
        LANGUAGE_KEYWORDS,
        CERTIFICATION_KEYWORDS,
        LOCATION_KEYWORDS,
    ] {
        for (_, terms) in group {
            for term in *terms {
                let term = term.trim().to_lowercase();
                if term.is_empty() || patterns.contains_key(&term) {
                    continue;
                }
                let pattern = format!(r"(?:^|[^a-z0-9-]){}(?:[^a-z0-9-]|$)", regex::escape(&term));
                if let Ok(regex) = Regex::new(&pattern) {
                    patterns.insert(term, regex);
                }
            }
        }
    }
    patterns
});

pub fn extract_cv_text(key: &str, raw: &[u8]) -> Result<String, String> {
    let lower = key.to_lowercase();
    if lower.ends_with(".pdf") {
        return extract_pdf_text(raw);
    }
    if lower.ends_with(".docx") {
        return extract_docx_text(raw);
    }
    if lower.ends_with(".doc") {
        return Err(
            "legacy .doc CV parsing is not supported; ask candidate for PDF or DOCX".into(),
        );
    }
    if raw.starts_with(b"%PDF") {
        return extract_pdf_text(raw);
    }
    if raw.len() >= 4 && raw[0] == b'P' && raw[1] == b'K' {
        return extract_docx_text(raw);
    }
    Err("unsupported CV format".into())
}

pub fn normalize_cv_text(text: &str) -> String {
    WHITESPACE_RE.replace_all(text, " ").trim().to_string()
}

pub fn summarize_cv_text(text: &str) -> String {
    text.chars()
        .take(MAX_CV_SUMMARY_RUNES)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn truncate_bytes(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut cut = 0usize;
    for (index, _) in text.char_indices() {
        if index > max_bytes {
            break;
        }
        cut = index;
    }
    if cut == 0 {
        return String::new();
    }
    text[..cut].trim().to_string()
}

pub fn build_cv_profile(text: &str) -> CVProfile {
    let lower = text.to_lowercase();
    CVProfile {
        skills: match_cv_keywords(&lower, SKILL_KEYWORDS),
        functions: match_cv_keywords(&lower, FUNCTION_KEYWORDS),
        industries: match_cv_keywords(&lower, INDUSTRY_KEYWORDS),
        role_titles: match_cv_keywords(&lower, ROLE_KEYWORDS),
        education: match_cv_keywords(&lower, EDUCATION_KEYWORDS),
        languages: match_cv_keywords(&lower, LANGUAGE_KEYWORDS),
        certifications: match_cv_keywords(&lower, CERTIFICATION_KEYWORDS),
        locations: match_cv_keywords(&lower, LOCATION_KEYWORDS),
        availability: detect_availability(&lower),
        salary_signals: detect_salary_signals(text),
        years_experience: detect_years_experience(text),
        seniority: detect_seniority(&lower),
    }
}

fn match_cv_keywords(lower_text: &str, keywords: &[KeywordGroup]) -> Vec<String> {
    let mut out = Vec::new();
    for (label, terms) in keywords {
        for term in *terms {
            let key = term.trim().to_lowercase();
            if let Some(pattern) = KEYWORD_PATTERNS.get(&key) {
                if pattern.is_match(lower_text) {
                    out.push((*label).to_string());
                    break;
                }
            }
        }
    }
    unique_sorted(out)
}

fn detect_seniority(lower_text: &str) -> String {
    if lower_text.contains("chief ")
        || lower_text.contains("director")
        || lower_text.contains("head of")
    {
        return "Executive".into();
    }
    if lower_text.contains("lead ")
        || lower_text.contains("manager")
        || lower_text.contains("senior")
    {
        return "Senior".into();
    }
    if lower_text.contains("mid-level") || lower_text.contains("mid level") {
        return "Mid-level".into();
    }
    if lower_text.contains("junior")
        || lower_text.contains("intern")
        || lower_text.contains("entry level")
    {
        return "Junior".into();
    }
    String::new()
}

fn detect_years_experience(text: &str) -> String {
    let mut max_years = 0i32;
    for captures in YEARS_EXPERIENCE_RE.captures_iter(text) {
        if let Some(value) = captures.get(1) {
            if let Ok(years) = value.as_str().parse::<i32>() {
                if years > max_years {
                    max_years = years;
                }
            }
        }
    }
    if max_years == 0 {
        String::new()
    } else {
        format!("{max_years}+ years")
    }
}

fn detect_availability(lower_text: &str) -> String {
    if lower_text.contains("immediately available") || lower_text.contains("available immediately")
    {
        return "Immediate".into();
    }
    if lower_text.contains("2 weeks") || lower_text.contains("two weeks") {
        return "2 weeks".into();
    }
    if lower_text.contains("1 month") || lower_text.contains("one month") {
        return "1 month".into();
    }
    if lower_text.contains("notice period") {
        return "Notice period mentioned".into();
    }
    String::new()
}

fn detect_salary_signals(text: &str) -> Vec<String> {
    let matches: Vec<String> = SALARY_SIGNAL_RE
        .find_iter(text)
        .take(8)
        .map(|m| m.as_str().to_string())
        .collect();
    unique_sorted(matches)
}

fn unique_sorted(values: Vec<String>) -> Vec<String> {
    if values.is_empty() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(values.len());
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_string());
        }
    }
    out.sort();
    out
}

pub fn process_cv_target_bytes(
    source: &str,
    id: i64,
    key: &str,
    raw: &[u8],
    size: i64,
) -> CVProcessingResult {
    let mut result = CVProcessingResult {
        source: source.to_string(),
        id,
        status: "processed".into(),
        ..Default::default()
    };
    if size > MAX_CV_EXTRACTION_BYTES as i64 || raw.len() > MAX_CV_EXTRACTION_BYTES {
        result.status = "error".into();
        result.error = "CV is too large to extract".into();
        return result;
    }
    let text = match extract_cv_text(key, raw) {
        Ok(text) => text,
        Err(error) => {
            result.status = "error".into();
            result.error = error;
            return result;
        }
    };
    let text = normalize_cv_text(&text);
    result.extracted_text = truncate_bytes(&text, MAX_CV_STORED_TEXT_BYTES);
    result.summary = summarize_cv_text(&result.extracted_text);
    result.profile = build_cv_profile(&result.extracted_text);
    result
}

impl Service {
    pub async fn process_pending_cvs(&self) -> Result<(), AppError> {
        let targets = self
            .repo
            .list_pending_cv_processing_targets(CV_PROCESSING_BATCH_SIZE)
            .await?;
        if targets.is_empty() {
            return Ok(());
        }
        let storage = match onion_platform::storage::Storage::from_env_checked() {
            Ok(storage) => storage,
            Err(error) => {
                let message = format!("cv storage unavailable: {error}");
                let mut update_error: Option<String> = None;
                for target in &targets {
                    let result = CVProcessingResult {
                        source: target.source.clone(),
                        id: target.id,
                        status: "error".into(),
                        error: message.clone(),
                        ..Default::default()
                    };
                    if let Err(error) = self.repo.update_cv_processing_result(&result).await {
                        update_error.get_or_insert_with(|| error.to_string());
                    }
                }
                return Err(AppError::Other(match update_error {
                    Some(error) => format!("{message}\n{error}"),
                    None => message,
                }));
            }
        };
        for target in targets {
            let result = download_and_process(&storage, &target).await;
            self.repo.update_cv_processing_result(&result).await?;
        }
        Ok(())
    }
}

pub async fn process_pending_cvs(pool: &MySqlPool) -> Result<(), AppError> {
    let service = Service::new(Repository::new(pool.clone()), String::new());
    service.process_pending_cvs().await
}

pub async fn process_cvs(pool: &MySqlPool) -> Result<(), AppError> {
    process_pending_cvs(pool).await
}

async fn download_and_process(
    storage: &onion_platform::storage::Storage,
    target: &CVProcessingTarget,
) -> CVProcessingResult {
    let mut result = CVProcessingResult {
        source: target.source.clone(),
        id: target.id,
        status: "processed".into(),
        ..Default::default()
    };
    let response = match storage.get(&target.cv_key).await {
        Ok(response) => response,
        Err(error) => {
            result.status = "error".into();
            result.error = error.to_string();
            return result;
        }
    };
    if response.meta.size > MAX_CV_EXTRACTION_BYTES as u64 {
        result.status = "error".into();
        result.error = "CV is too large to extract".into();
        return result;
    }
    let mut stream = response.into_stream();
    let mut raw = Vec::new();
    loop {
        match stream.try_next().await {
            Ok(Some(chunk)) => {
                raw.extend_from_slice(&chunk);
                if raw.len() > MAX_CV_EXTRACTION_BYTES {
                    result.status = "error".into();
                    result.error = "CV is too large to extract".into();
                    return result;
                }
            }
            Ok(None) => break,
            Err(error) => {
                result.status = "error".into();
                result.error = error.to_string();
                return result;
            }
        }
    }
    process_cv_target_bytes(
        &target.source,
        target.id,
        &target.cv_key,
        &raw,
        raw.len() as i64,
    )
}

// ── DOCX extraction ──────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
struct ZipEntry {
    method: u16,
    compressed_size: usize,
    local_offset: usize,
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, String> {
    let bytes = data.get(offset..offset + 2).ok_or("invalid zip archive")?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    let bytes = data.get(offset..offset + 4).ok_or("invalid zip archive")?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn find_bytes(data: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || data.len() < needle.len() {
        return None;
    }
    data.windows(needle.len())
        .position(|window| window == needle)
}

fn find_zip_entry(data: &[u8], target: &[u8]) -> Result<Option<ZipEntry>, String> {
    let search_start = data.len().saturating_sub(65557);
    let eocd = data[search_start..]
        .windows(4)
        .rposition(|window| window == b"PK\x05\x06")
        .map(|position| search_start + position)
        .ok_or("invalid zip archive")?;
    let entries = read_u16(data, eocd + 10)? as usize;
    let cd_size = read_u32(data, eocd + 12)? as usize;
    let cd_offset = read_u32(data, eocd + 16)? as usize;
    if cd_offset.saturating_add(cd_size) > data.len() {
        return Err("invalid zip archive".into());
    }
    let mut pos = cd_offset;
    for _ in 0..entries {
        if data.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return Err("invalid zip archive".into());
        }
        let method = read_u16(data, pos + 10)?;
        let compressed_size = read_u32(data, pos + 20)? as usize;
        let name_len = read_u16(data, pos + 28)? as usize;
        let extra_len = read_u16(data, pos + 30)? as usize;
        let comment_len = read_u16(data, pos + 32)? as usize;
        let local_offset = read_u32(data, pos + 42)? as usize;
        let name_start = pos + 46;
        let name = data
            .get(name_start..name_start + name_len)
            .ok_or("invalid zip archive")?;
        if name == target {
            return Ok(Some(ZipEntry {
                method,
                compressed_size,
                local_offset,
            }));
        }
        pos = pos
            .checked_add(46 + name_len + extra_len + comment_len)
            .ok_or("invalid zip archive")?;
        if pos > data.len() {
            return Err("invalid zip archive".into());
        }
    }
    Ok(None)
}

fn read_limited_bytes(mut reader: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        let remaining = limit.saturating_add(1).saturating_sub(out.len());
        if remaining == 0 {
            break;
        }
        let take = read.min(remaining);
        out.extend_from_slice(&buffer[..take]);
        if out.len() > limit {
            break;
        }
    }
    Ok(out)
}

fn read_zip_entry(data: &[u8], entry: ZipEntry, limit: usize) -> Result<Vec<u8>, String> {
    if data.get(entry.local_offset..entry.local_offset + 4) != Some(b"PK\x03\x04") {
        return Err("invalid zip archive".into());
    }
    let name_len = read_u16(data, entry.local_offset + 26)? as usize;
    let extra_len = read_u16(data, entry.local_offset + 28)? as usize;
    let start = entry.local_offset + 30 + name_len + extra_len;
    let end = start
        .checked_add(entry.compressed_size)
        .ok_or("invalid zip archive")?;
    let compressed = data.get(start..end).ok_or("invalid zip archive")?;
    match entry.method {
        0 => {
            let mut out = compressed.to_vec();
            if out.len() > limit {
                out.truncate(limit + 1);
            }
            Ok(out)
        }
        8 => read_limited_bytes(
            flate2::read::DeflateDecoder::new(Cursor::new(compressed)),
            limit,
        ),
        _ => Err("unsupported zip compression".into()),
    }
}

fn decode_xml_entities(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw[index] != b'&' {
            out.push(raw[index]);
            index += 1;
            continue;
        }
        let Some(relative) = raw[index..].iter().position(|byte| *byte == b';') else {
            out.push(raw[index]);
            index += 1;
            continue;
        };
        let end = index + relative;
        let entity = &raw[index + 1..end];
        match entity {
            b"amp" => out.push(b'&'),
            b"lt" => out.push(b'<'),
            b"gt" => out.push(b'>'),
            b"quot" => out.push(b'"'),
            b"apos" => out.push(b'\''),
            _ if entity.starts_with(b"#x") || entity.starts_with(b"#X") => {
                let text = String::from_utf8_lossy(&entity[2..]);
                if let Ok(value) = u32::from_str_radix(&text, 16) {
                    if let Some(ch) = char::from_u32(value) {
                        let mut buffer = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                    }
                }
            }
            _ if entity.starts_with(b"#") => {
                let text = String::from_utf8_lossy(&entity[1..]);
                if let Ok(value) = text.parse::<u32>() {
                    if let Some(ch) = char::from_u32(value) {
                        let mut buffer = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                    }
                }
            }
            _ => {
                out.push(b'&');
                out.extend_from_slice(entity);
                out.push(b';');
            }
        }
        index = end + 1;
    }
    out
}

fn append_xml_token(out: &mut Vec<u8>, token: &[u8]) {
    if out.len() >= MAX_CV_EXTRACTED_TEXT_BYTES {
        return;
    }
    let remaining = MAX_CV_EXTRACTED_TEXT_BYTES - out.len();
    let take = token.len().min(remaining);
    out.extend_from_slice(&token[..take]);
    if out.len() < MAX_CV_EXTRACTED_TEXT_BYTES {
        out.push(b' ');
    }
}

fn extract_word_xml_text(data: &[u8]) -> String {
    let mut out = Vec::new();
    let mut index = 0;
    while index < data.len() {
        if data[index] == b'<' {
            if data[index..].starts_with(b"<!--") {
                index = find_bytes(&data[index + 4..], b"-->")
                    .map(|position| index + 4 + position + 3)
                    .unwrap_or(data.len());
            } else if data[index..].starts_with(b"<![CDATA[") {
                let start = index + 9;
                if let Some(position) = find_bytes(&data[start..], b"]]>") {
                    append_xml_token(&mut out, &data[start..start + position]);
                    index = start + position + 3;
                } else {
                    append_xml_token(&mut out, &data[start..]);
                    break;
                }
            } else if data[index..].starts_with(b"<?") {
                index = find_bytes(&data[index + 2..], b"?>")
                    .map(|position| index + 2 + position + 2)
                    .unwrap_or(data.len());
            } else if data[index..].starts_with(b"<!") {
                index = find_bytes(&data[index + 2..], b">")
                    .map(|position| index + 2 + position + 1)
                    .unwrap_or(data.len());
            } else {
                let mut cursor = index + 1;
                let mut quote: Option<u8> = None;
                while cursor < data.len() {
                    let byte = data[cursor];
                    if let Some(active) = quote {
                        if byte == active {
                            quote = None;
                        }
                    } else if byte == b'"' || byte == b'\'' {
                        quote = Some(byte);
                    } else if byte == b'>' {
                        cursor += 1;
                        break;
                    }
                    cursor += 1;
                }
                index = cursor;
            }
        } else {
            let end = data[index..]
                .iter()
                .position(|byte| *byte == b'<')
                .map(|position| index + position)
                .unwrap_or(data.len());
            let decoded = decode_xml_entities(&data[index..end]);
            append_xml_token(&mut out, &decoded);
            index = end;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_docx_text(raw: &[u8]) -> Result<String, String> {
    let entry =
        find_zip_entry(raw, b"word/document.xml")?.ok_or("DOCX missing word/document.xml")?;
    let data = read_zip_entry(raw, entry, MAX_CV_EXTRACTED_XML_BYTES)?;
    Ok(extract_word_xml_text(&data))
}

// ── PDF extraction ───────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct PdfObject {
    id: i64,
    dict: Vec<u8>,
    stream: Option<Vec<u8>>,
}

fn parse_pdf_objects(data: &[u8]) -> Vec<PdfObject> {
    let mut objects = Vec::new();
    let mut cursor = 0usize;
    while cursor + 3 <= data.len() {
        let Some(relative) = find_bytes(&data[cursor..], b"obj") else {
            break;
        };
        let obj_pos = cursor + relative;
        if obj_pos > 0 && !data[obj_pos - 1].is_ascii_whitespace() {
            cursor = obj_pos + 3;
            continue;
        }
        let after = obj_pos + 3;
        if after < data.len() && !data[after].is_ascii_whitespace() && data[after] != b'<' {
            cursor = after;
            continue;
        }
        let mut number_end = obj_pos;
        while number_end > 0 && data[number_end - 1].is_ascii_whitespace() {
            number_end -= 1;
        }
        let gen_start = {
            let mut pos = number_end;
            while pos > 0 && data[pos - 1].is_ascii_digit() {
                pos -= 1;
            }
            pos
        };
        if gen_start == number_end {
            cursor = after;
            continue;
        }
        let mut before_gen = gen_start;
        while before_gen > 0 && data[before_gen - 1].is_ascii_whitespace() {
            before_gen -= 1;
        }
        let id_start = {
            let mut pos = before_gen;
            while pos > 0 && data[pos - 1].is_ascii_digit() {
                pos -= 1;
            }
            pos
        };
        if id_start == before_gen {
            cursor = after;
            continue;
        }
        let id = String::from_utf8_lossy(&data[id_start..before_gen])
            .parse::<i64>()
            .unwrap_or(0);
        if id <= 0 {
            cursor = after;
            continue;
        }
        let body_start = {
            let mut pos = after;
            while pos < data.len() && data[pos].is_ascii_whitespace() {
                pos += 1;
            }
            pos
        };
        let endobj =
            find_bytes(&data[body_start..], b"endobj").map(|position| body_start + position);
        let stream_pos = find_bytes(&data[body_start..], b"stream")
            .map(|position| body_start + position)
            .filter(|position| endobj.is_none_or(|end| *position < end));
        if let Some(stream_pos) = stream_pos {
            let dict = data[body_start..stream_pos].to_vec();
            let mut data_start = stream_pos + 6;
            if data.get(data_start) == Some(&b'\r') {
                data_start += 1;
                if data.get(data_start) == Some(&b'\n') {
                    data_start += 1;
                }
            } else if data.get(data_start) == Some(&b'\n') {
                data_start += 1;
            }
            let length = parse_pdf_dict_int(&dict, b"/Length");
            let endstream =
                find_bytes(&data[data_start..], b"endstream").map(|position| data_start + position);
            let stream_end = match (length, endstream) {
                (Some(length), Some(endstream)) if data_start + length <= endstream => {
                    data_start + length
                }
                (_, Some(endstream)) => endstream,
                (Some(length), None) if data_start + length <= data.len() => data_start + length,
                _ => data_start,
            };
            let stream = data.get(data_start..stream_end).map(|slice| slice.to_vec());
            let mut next = endstream.map(|position| position + 9).unwrap_or(stream_end);
            if let Some(relative) = find_bytes(&data[next..], b"endobj") {
                next += relative + 6;
            }
            objects.push(PdfObject { id, dict, stream });
            cursor = next.max(after);
        } else {
            let end = endobj.unwrap_or(data.len());
            objects.push(PdfObject {
                id,
                dict: data[body_start..end].to_vec(),
                stream: None,
            });
            cursor = (end + 6).min(data.len()).max(after);
        }
    }
    objects
}

fn parse_pdf_dict_int(dict: &[u8], key: &[u8]) -> Option<usize> {
    let position = find_bytes(dict, key)?;
    let mut cursor = position + key.len();
    while cursor < dict.len() && dict[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    let start = cursor;
    while cursor < dict.len() && dict[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if start == cursor {
        return None;
    }
    String::from_utf8_lossy(&dict[start..cursor]).parse().ok()
}

fn parse_pdf_refs(dict: &[u8], key: &[u8]) -> Vec<i64> {
    let mut refs = Vec::new();
    let Some(position) = find_bytes(dict, key) else {
        return refs;
    };
    let mut cursor = position + key.len();
    while cursor < dict.len() && dict[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if dict.get(cursor) == Some(&b'[') {
        cursor += 1;
        while cursor < dict.len() {
            while cursor < dict.len()
                && (dict[cursor].is_ascii_whitespace() || dict[cursor] == b',')
            {
                cursor += 1;
            }
            if dict.get(cursor) == Some(&b']') || cursor >= dict.len() {
                break;
            }
            let number_start = cursor;
            while cursor < dict.len() && dict[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if number_start == cursor {
                cursor += 1;
                continue;
            }
            let first: i64 = String::from_utf8_lossy(&dict[number_start..cursor])
                .parse()
                .unwrap_or(0);
            let mut probe = cursor;
            while probe < dict.len() && dict[probe].is_ascii_whitespace() {
                probe += 1;
            }
            let gen_start = probe;
            while probe < dict.len() && dict[probe].is_ascii_digit() {
                probe += 1;
            }
            if gen_start == probe {
                cursor = probe;
                continue;
            }
            while probe < dict.len() && dict[probe].is_ascii_whitespace() {
                probe += 1;
            }
            if dict.get(probe) == Some(&b'R') {
                refs.push(first);
                cursor = probe + 1;
            } else {
                cursor = probe;
            }
        }
    } else {
        let number_start = cursor;
        while cursor < dict.len() && dict[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if number_start == cursor {
            return refs;
        }
        let id: i64 = String::from_utf8_lossy(&dict[number_start..cursor])
            .parse()
            .unwrap_or(0);
        let mut probe = cursor;
        while probe < dict.len() && dict[probe].is_ascii_whitespace() {
            probe += 1;
        }
        let gen_start = probe;
        while probe < dict.len() && dict[probe].is_ascii_digit() {
            probe += 1;
        }
        if gen_start == probe {
            return refs;
        }
        while probe < dict.len() && dict[probe].is_ascii_whitespace() {
            probe += 1;
        }
        if dict.get(probe) == Some(&b'R') && id > 0 {
            refs.push(id);
        }
    }
    refs
}

fn pdf_object_type(object: &PdfObject) -> String {
    let Some(position) = find_bytes(&object.dict, b"/Type") else {
        return String::new();
    };
    let mut cursor = position + 5;
    while cursor < object.dict.len() && object.dict[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if object.dict.get(cursor) != Some(&b'/') {
        return String::new();
    }
    cursor += 1;
    let start = cursor;
    while cursor < object.dict.len()
        && (object.dict[cursor].is_ascii_alphanumeric() || object.dict[cursor] == b'-')
    {
        cursor += 1;
    }
    String::from_utf8_lossy(&object.dict[start..cursor]).into_owned()
}

fn collect_pdf_pages(
    id: i64,
    objects: &HashMap<i64, PdfObject>,
    visited: &mut HashSet<i64>,
    pages: &mut Vec<i64>,
) {
    if !visited.insert(id) {
        return;
    }
    let Some(object) = objects.get(&id) else {
        return;
    };
    match pdf_object_type(object).as_str() {
        "Pages" => {
            for child in parse_pdf_refs(&object.dict, b"/Kids") {
                collect_pdf_pages(child, objects, visited, pages);
            }
        }
        "Page" => pages.push(id),
        _ => {}
    }
}

struct PdfPageContent {
    streams: Vec<(Vec<u8>, Vec<u8>)>,
}

fn pdf_stream_uses_flate(dict: &[u8]) -> Result<bool, String> {
    let Some(position) = find_bytes(dict, b"/Filter") else {
        return Ok(false);
    };
    let mut cursor = position + 7;
    while cursor < dict.len() && dict[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if dict[cursor..].starts_with(b"/FlateDecode") {
        return Ok(true);
    }
    if dict.get(cursor) == Some(&b'[') {
        let end = dict[cursor..]
            .iter()
            .position(|byte| *byte == b']')
            .map(|p| cursor + p)
            .unwrap_or(dict.len());
        let inside = &dict[cursor..end];
        if find_bytes(inside, b"/FlateDecode").is_some() {
            // Reject streams that also rely on another filter we cannot decode.
            let count = inside
                .split(|byte| *byte == b'/')
                .filter(|part| {
                    part.starts_with(b"FlateDecode")
                        || part.starts_with(b"ASCII")
                        || part.starts_with(b"LZW")
                        || part.starts_with(b"RunLength")
                })
                .count();
            if count <= 1 {
                return Ok(true);
            }
        }
    }
    Err("unsupported PDF filter".into())
}

fn decode_pdf_stream(dict: &[u8], stream: &[u8], budget: usize) -> Result<Option<Vec<u8>>, String> {
    let flate = pdf_stream_uses_flate(dict)?;
    if !flate {
        if stream.len() > budget {
            return Ok(None);
        }
        return Ok(Some(stream.to_vec()));
    }
    {
        let mut decoder = ZlibDecoder::new(Cursor::new(stream));
        let mut total = 0usize;
        let mut buffer = [0u8; 8192];
        loop {
            match decoder.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    total = total.saturating_add(read);
                    if total > budget {
                        return Ok(None);
                    }
                }
                Err(_) => return Ok(None),
            }
        }
    }
    let mut decoder = ZlibDecoder::new(Cursor::new(stream));
    let mut out = Vec::with_capacity(budget.min(64 << 10));
    let mut buffer = [0u8; 8192];
    loop {
        match decoder.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => out.extend_from_slice(&buffer[..read]),
            Err(_) => return Ok(None),
        }
    }
    Ok(Some(out))
}

fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xfe, 0xff]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xff, 0xfe]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    bytes.iter().map(|byte| *byte as char).collect()
}

fn parse_pdf_literal(data: &[u8], start: usize) -> (String, usize) {
    let mut out = Vec::new();
    let mut index = start + 1;
    let mut depth = 1usize;
    while index < data.len() && depth > 0 {
        let byte = data[index];
        match byte {
            b'\\' => {
                index += 1;
                if index >= data.len() {
                    break;
                }
                let escaped = data[index];
                match escaped {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'(' | b')' | b'\\' => out.push(escaped),
                    b'\r' => {
                        if data.get(index + 1) == Some(&b'\n') {
                            index += 1;
                        }
                    }
                    b'\n' => {}
                    b'0'..=b'7' => {
                        let mut value = (escaped - b'0') as u32;
                        let mut consumed = 0;
                        while consumed < 2 {
                            let Some(next) = data.get(index + 1) else {
                                break;
                            };
                            if !(b'0'..=b'7').contains(next) {
                                break;
                            }
                            value = value * 8 + (*next - b'0') as u32;
                            index += 1;
                            consumed += 1;
                        }
                        out.push((value & 0xff) as u8);
                    }
                    other => out.push(other),
                }
                index += 1;
            }
            b'(' => {
                depth += 1;
                out.push(byte);
                index += 1;
            }
            b')' => {
                depth -= 1;
                if depth > 0 {
                    out.push(byte);
                }
                index += 1;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    (decode_pdf_string(&out), index)
}

fn parse_pdf_hex(data: &[u8], start: usize) -> (String, usize) {
    let mut digits = Vec::new();
    let mut index = start + 1;
    while index < data.len() && data[index] != b'>' {
        let byte = data[index];
        if byte.is_ascii_hexdigit() {
            digits.push(byte);
        }
        index += 1;
    }
    if index < data.len() {
        index += 1;
    }
    if digits.len() % 2 == 1 {
        digits.push(b'0');
    }
    let bytes: Vec<u8> = digits
        .chunks_exact(2)
        .filter_map(|pair| {
            let text = String::from_utf8_lossy(pair);
            u8::from_str_radix(&text, 16).ok()
        })
        .collect();
    (decode_pdf_string(&bytes), index)
}

fn pdf_content_text(data: &[u8]) -> String {
    let mut out = String::new();
    let mut pending = String::new();
    let mut index = 0usize;
    let is_delimiter = |byte: u8| {
        byte.is_ascii_whitespace()
            || matches!(
                byte,
                b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
            )
    };
    while index < data.len() {
        match data[index] {
            b if b.is_ascii_whitespace() => index += 1,
            b'%' => {
                while index < data.len() && data[index] != b'\n' && data[index] != b'\r' {
                    index += 1;
                }
            }
            b'(' => {
                let (text, next) = parse_pdf_literal(data, index);
                pending.push_str(&text);
                index = next;
            }
            b'<' => {
                if data.get(index + 1) == Some(&b'<') {
                    index += 2;
                } else {
                    let (text, next) = parse_pdf_hex(data, index);
                    pending.push_str(&text);
                    index = next;
                }
            }
            b'[' => {
                index += 1;
                let mut depth = 1usize;
                while index < data.len() && depth > 0 {
                    match data[index] {
                        b'[' => {
                            depth += 1;
                            index += 1;
                        }
                        b']' => {
                            depth -= 1;
                            index += 1;
                        }
                        b'(' => {
                            let (text, next) = parse_pdf_literal(data, index);
                            pending.push_str(&text);
                            index = next;
                        }
                        b'<' if data.get(index + 1) != Some(&b'<') => {
                            let (text, next) = parse_pdf_hex(data, index);
                            pending.push_str(&text);
                            index = next;
                        }
                        _ => index += 1,
                    }
                }
            }
            b'/' => {
                index += 1;
                while index < data.len() && !is_delimiter(data[index]) {
                    index += 1;
                }
            }
            b'\'' | b'"' => {
                if !pending.is_empty() {
                    out.push_str(&pending);
                    pending.clear();
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                index += 1;
            }
            _ => {
                let start = index;
                while index < data.len() && !is_delimiter(data[index]) {
                    index += 1;
                }
                if start == index {
                    index += 1;
                    continue;
                }
                let token = &data[start..index];
                match token {
                    b"Tj" | b"TJ" | b"'" | b"\"" => {
                        if !pending.is_empty() {
                            out.push_str(&pending);
                            pending.clear();
                            if !out.ends_with('\n') {
                                out.push('\n');
                            }
                        }
                    }
                    b"Td" | b"TD" | b"T*" | b"Tm" | b"' " | b"ET" => {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if !pending.is_empty() {
        out.push_str(&pending);
    }
    out
}

fn extract_pdf_text(raw: &[u8]) -> Result<String, String> {
    if !raw.starts_with(b"%PDF") {
        return Err("invalid PDF header".into());
    }
    let objects_list = parse_pdf_objects(raw);
    let mut objects = HashMap::new();
    let mut order = Vec::new();
    for object in objects_list {
        if !objects.contains_key(&object.id) {
            order.push(object.id);
        }
        objects.insert(object.id, object);
    }
    let mut page_ids = Vec::new();
    let catalog_pages = objects
        .values()
        .find(|object| pdf_object_type(object) == "Catalog")
        .and_then(|object| parse_pdf_refs(&object.dict, b"/Pages").into_iter().next());
    if let Some(pages_id) = catalog_pages {
        let mut visited = HashSet::new();
        collect_pdf_pages(pages_id, &objects, &mut visited, &mut page_ids);
    }
    if page_ids.is_empty() {
        for id in &order {
            if let Some(object) = objects.get(id) {
                if pdf_object_type(object) == "Pages" {
                    let mut visited = HashSet::new();
                    collect_pdf_pages(*id, &objects, &mut visited, &mut page_ids);
                }
            }
        }
    }
    let mut pages: Vec<PdfPageContent> = Vec::new();
    for page_id in page_ids {
        let Some(page) = objects.get(&page_id) else {
            continue;
        };
        let mut content_ids = parse_pdf_refs(&page.dict, b"/Contents");
        if content_ids.is_empty() && page.stream.is_some() {
            content_ids.push(page_id);
        }
        let mut streams = Vec::new();
        for content_id in content_ids {
            if let Some(content) = objects.get(&content_id) {
                if let Some(stream) = &content.stream {
                    streams.push((content.dict.clone(), stream.clone()));
                }
            }
        }
        pages.push(PdfPageContent { streams });
    }
    if pages.is_empty() {
        // Fallback for PDFs without an explicit page tree: use non-image streams.
        for id in &order {
            let Some(object) = objects.get(id) else {
                continue;
            };
            if let Some(stream) = &object.stream {
                if find_bytes(&object.dict, b"/Subtype /Image").is_some() {
                    continue;
                }
                pages.push(PdfPageContent {
                    streams: vec![(object.dict.clone(), stream.clone())],
                });
            }
        }
    }
    if pages.is_empty() {
        return Err("unsupported PDF structure".into());
    }
    let mut out = String::new();
    let mut skipped = false;
    for (page_index, page) in pages.into_iter().enumerate() {
        if page_index >= MAX_CV_EXTRACTED_PDF_PAGES {
            break;
        }
        if out.len() >= MAX_CV_EXTRACTED_TEXT_BYTES {
            break;
        }
        let budget = MAX_CV_EXTRACTED_TEXT_BYTES - out.len();
        let mut combined = Vec::new();
        let mut fits = true;
        for (dict, stream) in &page.streams {
            match decode_pdf_stream(dict, stream, budget) {
                Ok(Some(decoded)) => {
                    if !combined.is_empty() {
                        combined.push(b'\n');
                    }
                    combined.extend_from_slice(&decoded);
                }
                Ok(None) => {
                    fits = false;
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        if !fits {
            skipped = true;
            continue;
        }
        out.push_str(&pdf_content_text(&combined));
    }
    if skipped && out.is_empty() {
        return Err("CV text is too large to extract".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_pdf(page_texts: &[String]) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let first_page_id = 4usize;
        let first_content_id = first_page_id + page_texts.len();
        let kids: Vec<String> = (0..page_texts.len())
            .map(|index| format!("{} 0 R", first_page_id + index))
            .collect();
        out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        let pages = format!(
            "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
            kids.join(" "),
            page_texts.len()
        );
        out.extend_from_slice(pages.as_bytes());
        out.extend_from_slice(
            b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
        );
        for index in 0..page_texts.len() {
            let page = format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>\nendobj\n",
                first_page_id + index,
                first_content_id + index
            );
            out.extend_from_slice(page.as_bytes());
        }
        for (index, text) in page_texts.iter().enumerate() {
            let content = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
            let header = format!(
                "{} 0 obj\n<< /Length {} >>\nstream\n",
                first_content_id + index,
                content.len()
            );
            out.extend_from_slice(header.as_bytes());
            out.extend_from_slice(content.as_bytes());
            out.extend_from_slice(b"\nendstream\nendobj\n");
        }
        out
    }

    fn build_docx(document_xml: &str) -> Vec<u8> {
        let name = b"word/document.xml";
        let data = document_xml.as_bytes();
        let mut out = Vec::new();
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let cd_offset = out.len();
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(name);
        let cd_size = out.len() - cd_offset;
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&(cd_size as u32).to_le_bytes());
        out.extend_from_slice(&(cd_offset as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn extracts_docx_text_and_profile() {
        let raw = build_docx(
            r#"<w:document><w:body><w:p><w:r><w:t>Retail operations manager with payroll &amp; inventory experience.</w:t></w:r></w:p></w:body></w:document>"#,
        );
        let result = process_cv_target_bytes(
            "talent",
            7,
            "voxhire/applications/operations/resume.docx",
            &raw,
            raw.len() as i64,
        );
        assert_eq!(result.status, "processed", "error: {}", result.error);
        assert!(result.extracted_text.contains("Retail operations manager"));
        assert!(result.extracted_text.contains("payroll & inventory"));
        assert!(result.summary.contains("payroll"));
        assert!(result
            .profile
            .functions
            .iter()
            .any(|value| value.as_str() == "Operations"));
        assert!(result
            .profile
            .industries
            .iter()
            .any(|value| value.as_str() == "Retail"));
    }

    #[test]
    fn extracts_multi_page_pdf_and_skips_oversized_page() {
        let raw = build_pdf(&[
            "A".repeat((1 << 20) + 16),
            "Retail operations manager with payroll experience".into(),
        ]);
        let text = extract_cv_text("resume.pdf", &raw).expect("extract pdf");
        assert!(text.contains("Retail operations manager"), "text: {text}");
    }

    #[test]
    fn rejects_legacy_doc_and_unknown_formats() {
        assert_eq!(
            extract_cv_text("resume.doc", b"anything").unwrap_err(),
            "legacy .doc CV parsing is not supported; ask candidate for PDF or DOCX"
        );
        assert_eq!(
            extract_cv_text("resume.txt", b"plain text").unwrap_err(),
            "unsupported CV format"
        );
    }

    #[test]
    fn keyword_matching_respects_word_boundaries() {
        let profile =
            build_cv_profile("built data pipelines for three years of experience in e-commerce");
        assert!(!profile.skills.iter().any(|value| value.as_str() == "HR"));
        assert!(!profile
            .functions
            .iter()
            .any(|value| value.as_str() == "Design"));
        assert!(!profile
            .education
            .iter()
            .any(|value| value.as_str() == "Business"));

        let profile = build_cv_profile(
            "Human resources generalist with a bachelor degree in business administration, skilled in ui design and node.js",
        );
        for want in ["HR", "Design", "JavaScript"] {
            assert!(
                profile.skills.iter().any(|value| value.as_str() == want),
                "skills = {:?}, missing {want}",
                profile.skills
            );
        }
        assert!(profile
            .functions
            .iter()
            .any(|value| value.as_str() == "Design"));
        assert!(profile
            .education
            .iter()
            .any(|value| value.as_str() == "Bachelor's degree"));
        assert!(profile
            .education
            .iter()
            .any(|value| value.as_str() == "Business"));
    }

    #[test]
    fn truncate_bytes_does_not_split_runes() {
        assert_eq!(truncate_bytes("abcédef", 4), "abc");
    }
}
