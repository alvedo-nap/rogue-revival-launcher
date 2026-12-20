//! The launcher's releases on GitHub: the patch notes, and whether a newer
//! version is out.

use serde::Serialize;

/// The repository the releases are published to.
pub const GITHUB_REPO: &str = "alvedo-nap/rogue-revival-launcher";

/// A published release.
#[derive(Debug, Clone, Serialize)]
pub struct Release {
    /// "1.2.0", without the tag's "v".
    pub version: String,
    /// The release's title (the tag when it has none).
    pub title: String,
    /// When it was published, ISO 8601.
    pub date: String,
    /// Its notes, in Markdown.
    pub notes: String,
    /// Its page on GitHub.
    pub url: String,
    /// Its exe, else its page.
    pub download: String,
}

/// The published releases, latest first (drafts and pre-releases left out).
pub fn releases() -> Result<Vec<Release>, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=20");
    let response = ureq::get(&url)
        // GitHub refuses requests without a User-Agent.
        .set("User-Agent", concat!("rogue-revival-launcher/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(10))
        .call();
    let json: serde_json::Value = match response {
        Ok(response) => response.into_json().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(404, _)) => return Err("no release is published yet".to_string()),
        Err(e) => return Err(format!("GitHub did not answer: {e}")),
    };
    let list = json.as_array().ok_or("unexpected answer from GitHub")?;
    Ok(list
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false) && !r["prerelease"].as_bool().unwrap_or(false))
        .map(|r| {
            let tag = r["tag_name"].as_str().unwrap_or("").trim();
            let page = r["html_url"].as_str().unwrap_or("").to_string();
            let exe = r["assets"].as_array().and_then(|assets| {
                assets.iter().find_map(|a| {
                    let name = a["name"].as_str().unwrap_or("").to_ascii_lowercase();
                    (name.ends_with(".exe") || name.ends_with(".msi"))
                        .then(|| a["browser_download_url"].as_str().unwrap_or("").to_string())
                })
            });
            let title = r["name"].as_str().unwrap_or("").trim();
            Release {
                version: tag.trim_start_matches(['v', 'V']).to_string(),
                title: if title.is_empty() { tag.to_string() } else { title.to_string() },
                date: r["published_at"].as_str().unwrap_or("").to_string(),
                notes: r["body"].as_str().unwrap_or("").trim().to_string(),
                download: exe.filter(|u| !u.is_empty()).unwrap_or_else(|| page.clone()),
                url: page,
            }
        })
        .collect())
}

/// Whether version `a` is newer than `b` ("1.10.0" > "1.9.2"; a release
/// beats its own pre-releases).
pub fn newer(a: &str, b: &str) -> bool {
    key(a) > key(b)
}

fn key(version: &str) -> (u64, u64, u64, bool, String) {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let version = version.split('+').next().unwrap_or("");
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        pre.is_none(),
        pre.unwrap_or("").to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("1.10.0", "1.9.2"));
        assert!(newer("v0.2.0", "0.1.9"));
        assert!(newer("1.0.0", "1.0.0-beta"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("junk", "0.1.0"));
    }
}
