#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub page: String,
}

/// Compares dotted version numbers, ignoring a leading "v".
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(version: &str) -> Vec<i64> {
        version
            .trim_matches(|c: char| c == 'v' || c == 'V' || c.is_whitespace())
            .split('.')
            .map(|part| part.parse::<i64>().unwrap_or(0))
            .collect()
    }
    let mut new = parts(candidate);
    let mut old = parts(current);
    let count = new.len().max(old.len());
    new.resize(count, 0);
    old.resize(count, 0);
    old < new
}

#[cfg(feature = "network")]
#[derive(serde::Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
}

/// Reads the latest release of a GitHub repository given as "owner/name".
#[cfg(feature = "network")]
pub async fn latest_release(client: &reqwest::Client, repository: &str) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{repository}/releases/latest");
    let response = client
        .get(url)
        .header("User-Agent", "Inkwell")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Couldn't reach GitHub.".to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err("No release found.".to_string());
    }
    let release: GithubRelease = response.json().await.map_err(|error| error.to_string())?;
    Ok(Release {
        version: release.tag_name.trim_start_matches('v').to_string(),
        page: release.html_url,
    })
}

/// Parses a release response without the network, for tests.
#[cfg(feature = "network")]
pub fn parse_release(data: &[u8]) -> Result<Release, String> {
    let release: GithubRelease = serde_json::from_slice(data).map_err(|error| error.to_string())?;
    Ok(Release {
        version: release.tag_name.trim_start_matches('v').to_string(),
        page: release.html_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v1.6.0", "1.5.0"));
        assert!(is_newer("1.5.1", "1.5"));
        assert!(!is_newer("1.5.0", "1.5.0"));
        assert!(!is_newer("1.4.9", "1.5.0"));
        assert!(is_newer("2.0.0", "1.6.0"));
    }

    #[test]
    fn compares_versions_with_varying_lengths_and_junk() {
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(!is_newer("1.9.9", "1.10.0"));
        assert!(!is_newer("v2.0.0", "2.0.0"));
        assert!(is_newer("2.0.1", "2.0"));
        assert!(!is_newer("2.0", "2.0.0"));
        // A non-numeric part counts as 0 rather than failing.
        assert!(is_newer("2.0.1", "2.0.x"));
        assert!(!is_newer("2.0.x", "2.0.0"));
    }

    #[cfg(feature = "network")]
    #[test]
    fn parses_release_json() {
        let release = parse_release(
            br#"{"tag_name":"v2.1.0","html_url":"https://github.com/x/y/releases/tag/v2.1.0"}"#,
        )
        .unwrap();
        assert_eq!(release.version, "2.1.0");
        assert_eq!(release.page, "https://github.com/x/y/releases/tag/v2.1.0");
        assert_eq!(
            parse_release(br#"{"tag_name":"v1.6.0","html_url":"https://example.com/r"}"#)
                .unwrap()
                .version,
            "1.6.0"
        );
        assert!(parse_release(b"not json").is_err());
        assert!(parse_release(br#"{"html_url":"https://example.com"}"#).is_err());
    }
}
