//! Logins with a name and a password (HTTP basic authentication), and where they may be sent.
//!
//! A password is only ever held in memory. It goes to the website it was given for and nowhere
//! else: not to another port, not without encryption unless the user started there, and not to
//! the browser that runs JavaScript.

use url::Url;

/// A login for one host.
pub struct Login {
    /// Host name in lower case, optionally with `:port`.
    pub host: String,
    pub user: String,
    pub password: String,
}

/// The logins of a crawl, and the addresses the user started from.
pub struct Logins {
    all: Vec<Login>,
    /// Host, port and whether it is encrypted.
    roots: Vec<(String, Option<u16>, bool)>,
}

fn host_of(url: &Url) -> String {
    url.host_str().unwrap_or("").to_ascii_lowercase()
}

/// On this computer nothing travels over a network.
fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

/// True if a login sent to this address could be read on the way.
pub fn is_open(url: &Url) -> bool {
    url.scheme() != "https" && !is_local(url)
}

impl Logins {
    pub fn new(all: Vec<Login>, roots: &[Url]) -> Logins {
        let mut roots: Vec<_> = roots
            .iter()
            .map(|u| (host_of(u), u.port(), u.scheme() == "https"))
            .collect();
        roots.sort_unstable();
        roots.dedup();
        Logins { all, roots }
    }

    /// The login for an address, if there is one that may be sent there.
    pub fn for_url(&self, url: &Url) -> Option<&Login> {
        if self.all.is_empty() {
            return None;
        }
        let host = host_of(url);
        // Without encryption only where the user chose that: at the same host as an address
        // they started from, or anywhere if none of those was encrypted.
        let chosen = |(h, _, encrypted): &(String, Option<u16>, bool)| !encrypted && *h == host;
        if is_open(url)
            && !self.roots.iter().any(chosen)
            && self.roots.iter().any(|(_, _, encrypted)| *encrypted)
        {
            return None;
        }
        let with_port = url.port_or_known_default().map(|p| format!("{host}:{p}"));
        // Another port may be another service, so it has to be written or started from.
        let port_known = url.port().is_none()
            || self
                .roots
                .iter()
                .any(|(h, p, _)| *h == host && *p == url.port());
        self.all
            .iter()
            .find(|l| with_port.as_ref() == Some(&l.host) || (port_known && l.host == host))
    }
}

/// Takes the name and password out of an address like `https://name:password@example.com/`, so
/// that they aren't shown or saved with it.
pub fn take_from(url: &mut Url) -> Option<Login> {
    if url.username().is_empty() && url.password().is_none() {
        return None;
    }
    let plain = |s: &str| {
        percent_encoding::percent_decode_str(s)
            .decode_utf8_lossy()
            .into_owned()
    };
    let user = plain(url.username());
    let password = plain(url.password().unwrap_or(""));
    // Neither fails for addresses with a host.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    let host = match url.port() {
        Some(p) => format!("{}:{p}", host_of(url)),
        None => host_of(url),
    };
    Some(Login {
        host,
        user,
        password,
    })
}

/// The host in what someone writes as a website, which may be a whole address.
pub fn host_in(text: &str) -> String {
    let text = text.trim();
    let text = text.split_once("://").map_or(text, |(_, rest)| rest);
    let text = text.split(['/', '?', '#']).next().unwrap_or("");
    let text = text.rsplit('@').next().unwrap_or("");
    text.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(host: &str, roots: &[&str], to: &str) -> bool {
        let login = Login {
            host: host.into(),
            user: "u".into(),
            password: "p".into(),
        };
        let roots: Vec<Url> = roots.iter().map(|r| Url::parse(r).unwrap()).collect();
        let to = Url::parse(to).unwrap();
        Logins::new(vec![login], &roots).for_url(&to).is_some()
    }

    #[test]
    fn a_login_stays_with_its_website() {
        let start = ["https://example.com/"];
        assert!(sent("example.com", &start, "https://example.com/a"));
        for other in [
            "https://www.example.com/",
            "https://example.com.evil.test/",
            "https://evil.test/?example.com",
            "https://example.com@evil.test/",
            "https://example.com:8443/",
        ] {
            assert!(!sent("example.com", &start, other), "{other}");
        }
        // Another port, when it is written or started from.
        assert!(sent(
            "example.com:8443",
            &start,
            "https://example.com:8443/"
        ));
        assert!(!sent("example.com:8443", &start, "https://example.com/"));
        let port = ["https://example.com:8443/"];
        assert!(sent("example.com", &port, "https://example.com:8443/a"));
    }

    #[test]
    fn a_login_is_only_sent_unencrypted_where_the_user_started_so() {
        let to = "http://example.com/a";
        assert!(!sent("example.com", &["https://example.com/"], to));
        assert!(sent("example.com", &["http://example.com/"], to));
        assert!(sent("example.com", &["http://www.example.com/"], to));
        let both = ["https://example.com/", "http://other.test/"];
        assert!(!sent("example.com", &both, to));
        assert!(sent(
            "localhost:80",
            &["https://example.com/"],
            "http://localhost/"
        ));
        assert!(sent(
            "localhost",
            &["https://example.com/"],
            "http://localhost/"
        ));
    }

    #[test]
    fn a_login_is_taken_out_of_an_address() {
        let mut url = Url::parse("https://me%40x:p%3Aw%20d@Example.com:8443/a?b").unwrap();
        let l = take_from(&mut url).unwrap();
        assert_eq!(url.as_str(), "https://example.com:8443/a?b");
        assert_eq!(
            (l.host.as_str(), l.user.as_str(), l.password.as_str()),
            ("example.com:8443", "me@x", "p:w d")
        );
        assert!(take_from(&mut url).is_none());
        assert_eq!(
            host_in(" https://Test.example.com:81/a "),
            "test.example.com:81"
        );
        assert_eq!(host_in("u:p@example.com"), "example.com");
    }
}
