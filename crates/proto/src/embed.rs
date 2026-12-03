//! What an embed block may frame (Arugula #1801): [`PROVIDERS`], one row
//! per provider, said once. The daemon's embed block takes only a URL one of
//! them claims and frames that provider's embed form of it; the pages that
//! draw blocks name each row's [`Provider::frame_src`] in their CSP's
//! `frame-src` ([`frame_src`]), and nothing wider. Adding a provider is a
//! row here, reviewed like any change.
//!
//! The frame is the provider's own page on its own origin, sandboxed,
//! `credentialless` and sent no referrer: no session of the reader's goes
//! with it, so a page shows what anyone with its link may see. Any other
//! site is a browser block (`show kind port`), on an origin of its own.

use serde::{Deserialize, Serialize};

/// Who made a page an embed block frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EmbedProvider {
    GoogleDocs,
    GoogleSheets,
}

/// One provider: which URLs are its, and how it's framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    pub id: EmbedProvider,
    /// What people call it: "Open in Google Docs".
    pub name: &'static str,
    /// The only host its URLs may have (https, no port, no login).
    pub host: &'static str,
    /// The path its documents are under, before the document's id:
    /// `/document/d/` for `…/document/d/ID/edit`.
    pub path: &'static str,
    /// What follows the id in the framed URL: Google's read-only view.
    pub embed: &'static str,
    /// The origin its frame loads from, for the CSP's `frame-src`.
    pub frame_src: &'static str,
}

/// Every provider an embed block frames.
pub static PROVIDERS: &[Provider] = &[
    Provider {
        id: EmbedProvider::GoogleDocs,
        name: "Google Docs",
        host: "docs.google.com",
        path: "/document/d/",
        embed: "/preview",
        frame_src: "https://docs.google.com",
    },
    Provider {
        id: EmbedProvider::GoogleSheets,
        name: "Google Sheets",
        host: "docs.google.com",
        path: "/spreadsheets/d/",
        embed: "/preview",
        frame_src: "https://docs.google.com",
    },
];

impl EmbedProvider {
    /// Its row in [`PROVIDERS`].
    pub fn spec(self) -> &'static Provider {
        PROVIDERS.iter().find(|p| p.id == self).expect("every provider has a row")
    }
}

/// The `frame-src` sources the providers need, each once, in the table's
/// order: what a page's CSP adds to frame embed blocks.
pub fn frame_src() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for p in PROVIDERS {
        if !out.contains(&p.frame_src) {
            out.push(p.frame_src);
        }
    }
    out
}

/// A URL a provider claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Embeddable {
    pub provider: EmbedProvider,
    /// The document's own page, as given: where Open goes.
    pub url: String,
    /// What the frame loads: the provider's embed form of it.
    pub src: String,
}

/// What a refused URL is told: where else it can go.
pub const NOT_A_PROVIDER: &str = "An embed block frames only Google Docs and Google Sheets \
     (https://docs.google.com/document/d/… or /spreadsheets/d/…). \
     For any other page, open a browser block: show kind port with its url.";

/// `url`, if a provider claims it: https, the provider's host exactly,
/// no port or login, and a document's path (`/document/d/ID/…`, or with
/// Google's account index, `/document/u/1/d/ID/…`). Refused with
/// [`NOT_A_PROVIDER`]'s words otherwise.
pub fn embeddable(url: &str) -> Result<Embeddable, String> {
    let url = url.trim();
    let refuse = |why: &str| Err(format!("{why}. {NOT_A_PROVIDER}"));
    if url.len() > 2048 {
        return refuse("That URL is too long");
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return refuse("An embed's URL is https");
    };
    let (authority, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = authority.to_ascii_lowercase();
    // Only the path to its first `?` or `#`: the rest is the page's own.
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    for p in PROVIDERS {
        if host != p.host {
            continue;
        }
        let Some(id) = doc_id(path, p.path) else { continue };
        return Ok(Embeddable {
            provider: p.id,
            url: url.to_owned(),
            src: format!("https://{}{}{id}{}", p.host, p.path, p.embed),
        });
    }
    refuse("That isn't a Google Doc or Sheet")
}

/// The document's id in `path`, under `under` (`/document/d/`), with
/// Google's account index (`/document/u/1/d/`) allowed between. An id is
/// letters, digits, `-` and `_`.
fn doc_id<'a>(path: &'a str, under: &str) -> Option<&'a str> {
    let (app, _) = under.trim_start_matches('/').split_once('/')?;
    let rest = path.strip_prefix('/')?.strip_prefix(app)?.strip_prefix('/')?;
    let rest = match rest.strip_prefix("u/") {
        Some(r) => r.split_once('/').filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))?.1,
        None => rest,
    };
    let rest = rest.strip_prefix("d/")?;
    let id = rest.split('/').next()?;
    let ok =
        id.len() >= 10 && id.len() <= 200 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    // `d/e/…` is a page published to the web: not a document's id.
    (ok && id != "e").then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "1AbC_dEf-0123456789xyz";

    #[test]
    fn docs_and_sheets_are_framed_read_only() {
        let e = embeddable(&format!("https://docs.google.com/document/d/{DOC}/edit?tab=t.0#heading=h.1")).unwrap();
        assert_eq!(e.provider, EmbedProvider::GoogleDocs);
        assert_eq!(e.src, format!("https://docs.google.com/document/d/{DOC}/preview"));
        assert_eq!(e.url, format!("https://docs.google.com/document/d/{DOC}/edit?tab=t.0#heading=h.1"));
        let e = embeddable(&format!("https://docs.google.com/spreadsheets/d/{DOC}/edit#gid=0")).unwrap();
        assert_eq!(e.provider, EmbedProvider::GoogleSheets);
        assert_eq!(e.src, format!("https://docs.google.com/spreadsheets/d/{DOC}/preview"));
        // Its bare link, an account's index, and a host in capitals.
        for u in [
            format!("https://docs.google.com/document/d/{DOC}"),
            format!("https://docs.google.com/document/u/1/d/{DOC}/edit"),
            format!("https://DOCS.google.com/document/d/{DOC}/"),
        ] {
            assert_eq!(embeddable(&u).unwrap().src, format!("https://docs.google.com/document/d/{DOC}/preview"), "{u}");
        }
    }

    #[test]
    fn anything_else_is_refused_with_the_pointer() {
        for u in [
            format!("http://docs.google.com/document/d/{DOC}/edit"),
            format!("https://docs.google.com.evil.example/document/d/{DOC}/edit"),
            format!("https://evil.example/https://docs.google.com/document/d/{DOC}"),
            format!("https://user@docs.google.com/document/d/{DOC}/edit"),
            format!("https://docs.google.com:8443/document/d/{DOC}/edit"),
            format!("https://drive.google.com/file/d/{DOC}/view"),
            format!("https://docs.google.com/presentation/d/{DOC}/edit"),
            format!("https://docs.google.com/document/d/e/{DOC}/pub"),
            format!("https://docs.google.com/document/d/{DOC}%2F..%2F/edit"),
            "https://docs.google.com/document/d/short/edit".into(),
            "https://docs.google.com/document/u/x/d/1AbC_dEf-0123456789xyz".into(),
            "https://www.figma.com/file/abc".into(),
            "javascript:alert(1)".into(),
            "".into(),
        ] {
            let e = embeddable(&u).expect_err(&u);
            assert!(e.contains("show kind port"), "{u}: {e}");
        }
    }

    #[test]
    fn the_csp_frames_exactly_the_providers() {
        assert_eq!(frame_src(), ["https://docs.google.com"]);
        for p in PROVIDERS {
            assert!(p.frame_src == format!("https://{}", p.host), "{:?} frames its own host", p.id);
            assert!(frame_src().contains(&p.frame_src));
            assert_eq!(p.id.spec(), p);
        }
    }
}
