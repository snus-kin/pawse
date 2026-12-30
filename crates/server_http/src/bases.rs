use std::sync::atomic::{AtomicUsize, Ordering};

/// One server at up to two addresses (say a LAN one and a Tailscale one).
/// A request goes to the address that last worked; if that one cannot be
/// reached, to the other, which then becomes the one tried first. An answer
/// of any kind, an HTTP error included, counts as reached.
pub struct Bases {
    urls: Vec<String>,
    active: AtomicUsize,
}

fn tidy(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

impl Bases {
    pub fn new(primary: &str, backup: Option<&str>) -> Self {
        let mut urls = vec![tidy(primary)];
        urls.extend(backup.map(tidy).filter(|b| !b.is_empty() && *b != urls[0]));
        Self {
            urls,
            active: AtomicUsize::new(0),
        }
    }

    pub fn call<T>(&self, send: impl Fn(&str) -> Result<T, ureq::Error>) -> Result<T, ureq::Error> {
        let n = self.urls.len();
        let first = self.active.load(Ordering::Relaxed) % n;
        let mut last = None;
        for step in 0..n {
            let at = (first + step) % n;
            match send(&self.urls[at]) {
                Ok(value) => {
                    self.active.store(at, Ordering::Relaxed);
                    return Ok(value);
                }
                Err(e) if is_unreachable(&e) => last = Some(e),
                Err(e) => return Err(e),
            }
        }
        Err(last.expect("at least one address"))
    }
}

/// No answer from this address, as opposed to an answer that was an error.
fn is_unreachable(error: &ureq::Error) -> bool {
    matches!(
        error,
        ureq::Error::Io(_)
            | ureq::Error::Timeout(_)
            | ureq::Error::HostNotFound
            | ureq::Error::ConnectionFailed
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused() -> ureq::Error {
        ureq::Error::ConnectionFailed
    }

    #[test]
    fn falls_back_and_then_prefers_the_address_that_worked() {
        let bases = Bases::new("http://lan/", Some("http://ts"));
        let tried = std::cell::RefCell::new(Vec::new());
        let send = |url: &str| {
            tried.borrow_mut().push(url.to_string());
            if url == "http://ts" {
                Ok(1)
            } else {
                Err(refused())
            }
        };
        assert_eq!(bases.call(send).unwrap(), 1);
        assert_eq!(*tried.borrow(), ["http://lan", "http://ts"]);
        tried.borrow_mut().clear();
        bases.call(send).unwrap();
        assert_eq!(*tried.borrow(), ["http://ts"]);
    }

    #[test]
    fn an_http_error_does_not_switch_address() {
        let bases = Bases::new("http://lan", Some("http://ts"));
        let result: Result<(), _> = bases.call(|_| Err(ureq::Error::StatusCode(500)));
        assert!(matches!(result, Err(ureq::Error::StatusCode(500))));
    }

    #[test]
    fn a_missing_or_equal_backup_is_ignored() {
        assert_eq!(Bases::new("http://a", Some(" ")).urls.len(), 1);
        assert_eq!(Bases::new("http://a", Some("http://a/")).urls.len(), 1);
    }
}
