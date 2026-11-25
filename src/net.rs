//! Read-only Roblox public web API: in-app game search and live-info enrich.
//! No login, no cookies, no scraping — only Roblox's own public JSON endpoints,
//! the same data the website shows to everyone.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::iter::once;
use std::os::windows::ffi::OsStrExt;

/// A game result ready to play or save.
#[derive(Clone)]
pub struct GameInfo {
    pub name: String,
    pub place_id: String,
    pub playing: u64,
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(once(0)).collect()
}

/// HTTPS GET via WinHTTP (OS TLS). Returns the response body as a string.
fn http_get(host: &str, path: &str) -> Result<String, String> {
    let bytes = http_get_bytes(host, path)?;
    String::from_utf8(bytes).map_err(|_| "non-UTF8 response".to_string())
}

/// HTTPS GET via WinHTTP (OS TLS). Returns the raw response bytes.
fn http_get_bytes(host: &str, path: &str) -> Result<Vec<u8>, String> {
    use winapi::shared::minwindef::{DWORD, LPVOID};
    use winapi::um::winhttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    };

    struct Handle(winapi::um::winhttp::HINTERNET);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }

    unsafe {
        let agent = wide("robert_lox");
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err("WinHttpOpen failed".into());
        }
        WinHttpSetTimeouts(session.0, 12000, 12000, 12000, 12000);

        let host_w = wide(host);
        let conn = Handle(WinHttpConnect(session.0, host_w.as_ptr(), 443, 0));
        if conn.0.is_null() {
            return Err("WinHttpConnect failed".into());
        }

        let verb = wide("GET");
        let path_w = wide(path);
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err("WinHttpOpenRequest failed".into());
        }

        if WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) == 0 {
            return Err("WinHttpSendRequest failed".into());
        }
        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0 {
            return Err("WinHttpReceiveResponse failed".into());
        }

        let mut body: Vec<u8> = Vec::new();
        loop {
            let mut avail: DWORD = 0;
            if WinHttpQueryDataAvailable(req.0, &mut avail) == 0 {
                return Err("WinHttpQueryDataAvailable failed".into());
            }
            if avail == 0 {
                break;
            }
            let mut buf = vec![0u8; avail as usize];
            let mut read: DWORD = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as LPVOID, avail, &mut read) == 0 {
                return Err("WinHttpReadData failed".into());
            }
            if read == 0 {
                break;
            }
            buf.truncate(read as usize);
            body.extend_from_slice(&buf);
        }
        Ok(body)
    }
}

/// Percent-encode a query component.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// A throwaway v4-shaped session id for the search endpoint.
fn session_id() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let a = (n & 0xffff_ffff) as u32;
    let b = ((n >> 32) & 0xffff) as u16;
    let c = (((n >> 48) & 0x0fff) as u16) | 0x4000;
    let d = (((n >> 12) & 0x3fff) as u16) | 0x8000;
    let e = (n & 0xffff_ffff_ffff) as u64;
    format!("{a:08x}-{b:04x}-{c:04x}-{d:04x}-{e:012x}")
}

#[derive(serde::Deserialize)]
struct OmniResp {
    #[serde(rename = "searchResults")]
    search_results: Vec<OmniGroup>,
}
#[derive(serde::Deserialize)]
struct OmniGroup {
    #[serde(rename = "contentGroupType")]
    group_type: String,
    contents: Vec<OmniContent>,
}
#[derive(serde::Deserialize)]
struct OmniContent {
    #[serde(rename = "universeId")]
    universe_id: Option<u64>,
}

#[derive(serde::Deserialize)]
struct DetailsResp {
    data: Vec<Detail>,
}
#[derive(serde::Deserialize)]
struct Detail {
    id: u64,
    name: String,
    #[serde(rename = "rootPlaceId")]
    root_place_id: Option<u64>,
    playing: Option<u64>,
}

/// Search experiences by name. Returns playable results (name + place id +
/// live player count), most relevant first.
pub fn search_games(query: &str) -> Result<Vec<GameInfo>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    let path = format!(
        "/search-api/omni-search?searchQuery={}&pageType=all&sessionId={}",
        encode(q),
        session_id()
    );
    let body = http_get("apis.roblox.com", &path)?;
    let resp: OmniResp =
        serde_json::from_str(&body).map_err(|e| format!("search parse failed: {e}"))?;

    let mut ids: Vec<u64> = Vec::new();
    for group in resp.search_results {
        if group.group_type == "Game" {
            for c in group.contents {
                if let Some(u) = c.universe_id {
                    if !ids.contains(&u) {
                        ids.push(u);
                    }
                }
            }
        }
    }
    ids.truncate(18);
    if ids.is_empty() {
        return Ok(vec![]);
    }

    let details = game_details(&ids)?;
    let mut out = Vec::new();
    for u in &ids {
        if let Some(d) = details.get(u) {
            if let Some(pid) = d.root_place_id {
                out.push(GameInfo {
                    name: d.name.clone(),
                    place_id: pid.to_string(),
                    playing: d.playing.unwrap_or(0),
                });
            }
        }
    }
    Ok(out)
}

/// Fetch name / rootPlaceId / playing for a batch of universe ids.
fn game_details(ids: &[u64]) -> Result<HashMap<u64, Detail>, String> {
    let list = ids
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let body = http_get("games.roblox.com", &format!("/v1/games?universeIds={list}"))?;
    let resp: DetailsResp =
        serde_json::from_str(&body).map_err(|e| format!("details parse failed: {e}"))?;
    Ok(resp.data.into_iter().map(|d| (d.id, d)).collect())
}

#[derive(serde::Deserialize)]
struct UniverseResp {
    #[serde(rename = "universeId")]
    universe_id: u64,
}
#[derive(serde::Deserialize)]
struct IconResp {
    data: Vec<IconEntry>,
}
#[derive(serde::Deserialize)]
struct IconEntry {
    #[serde(rename = "imageUrl")]
    image_url: Option<String>,
}

fn split_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| "unexpected url scheme".to_string())?;
    match rest.find('/') {
        Some(i) => Ok((rest[..i].to_string(), rest[i..].to_string())),
        None => Ok((rest.to_string(), "/".to_string())),
    }
}

/// Fetch a game's official icon as PNG bytes (place id -> universe -> icon url
/// -> image bytes). Public, read-only thumbnails API.
pub fn fetch_icon_png(place_id: &str) -> Result<Vec<u8>, String> {
    let pid: u64 = place_id
        .trim()
        .parse()
        .map_err(|_| "invalid place id".to_string())?;
    let body = http_get(
        "apis.roblox.com",
        &format!("/universes/v1/places/{pid}/universe"),
    )?;
    let uni: UniverseResp =
        serde_json::from_str(&body).map_err(|e| format!("universe parse failed: {e}"))?;

    let ib = http_get(
        "thumbnails.roblox.com",
        &format!(
            "/v1/games/icons?universeIds={}&size=150x150&format=Png&isCircular=false",
            uni.universe_id
        ),
    )?;
    let icons: IconResp =
        serde_json::from_str(&ib).map_err(|e| format!("icon parse failed: {e}"))?;
    let url = icons
        .data
        .into_iter()
        .next()
        .and_then(|e| e.image_url)
        .ok_or_else(|| "no icon url".to_string())?;
    let (host, path) = split_url(&url)?;
    http_get_bytes(&host, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_icon() {
        // Run with `cargo test -- --nocapture live_icon`.
        let bytes = fetch_icon_png("2753915549").expect("icon fetch failed");
        eprintln!("icon bytes: {}", bytes.len());
        assert!(bytes.len() > 100, "icon too small");
        assert_eq!(&bytes[1..4], b"PNG", "not a PNG");
    }

    #[test]
    fn live_search() {
        // Network test: run with `cargo test -- --nocapture live_search`.
        let results = search_games("blox fruits").expect("search failed");
        eprintln!("got {} results", results.len());
        for g in results.iter().take(5) {
            eprintln!("  {} — place {} — {} playing", g.name, g.place_id, g.playing);
        }
        assert!(!results.is_empty(), "expected at least one result");
    }
}
