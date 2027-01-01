//! The HTTP shape of the feed (replication.md Section 3.2), independent of any HTTP library, so that a device's
//! firmware and a computer serve and fetch it with whatever server and client they have: the request's target, how a
//! reader signs a request as its Principal and a Node checks it, and the answer, a [`Feed`] as JSON.
//!
//! A request is `GET /bruce-db/v1/<Domain ID>/changes?generation=<g>&after=<n>&limit=<l>`, with the header
//! `Authorization: BruceDB key="<Key ID>", time="<signing time>", signature="<Base64>"`. The signature, by the reader's
//! Key, covers the method, the target as sent and the time, so that the Node, holding the reader's Key from its
//! public records, knows the Principal it serves (replication.md Section 3.3) and keeps nothing about it: a request
//! carries all that is needed to answer it (Section 2, principle 2). A signature older or newer than the Notary's
//! clock allowance is refused, so that a request copied off the network is not answered for long; within that time it
//! is answered with what it was answered before, which whoever copied it has already seen. The signature does not
//! hide what is served: an encrypted SC's payloads stay encrypted, and an unencrypted SC's travel as they are.
//!
//! A Full Copy (replication.md Section 5) is asked for in the same way, `GET /bruce-db/v1/<Domain ID>/copy?limit=<l>`
//! for its first page and `&token=<token>` for each after, the token being the one the last page gave, which the reader
//! passes back unread; it is answered with a [`CopyAnswer`] as JSON.

use anyhow::{Context, anyhow, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use bruce_graphql::bruce_id::BruceId;
use sha2::{Digest, Sha256};

use crate::node::{CopyAnswer, CopyToken};
use crate::record::{CLOCK_ALLOWANCE, Keys, Signer, verify};
use crate::records::Signature;
use crate::scalars::{Bytes, Time};
use crate::storage::{Cursor, Feed};

/// The start of every bruce-db request's path, with the version of this shape.
pub const PREFIX: &str = "/bruce-db/v1";

/// The scheme of the `Authorization` header.
pub const SCHEME: &str = "BruceDB";

/// The page a reader asks for when it names none.
pub const DEFAULT_PAGE: usize = 256;

pub use crate::node::MAX_PAGE;

/// A request to a Node, as its HTTP server gives it: the method, the target, the path and query as sent, the
/// `Authorization` header, if there is one, and the body, empty for a GET. A request which changes something is a POST,
/// with what it says in its body.
#[derive(Debug, Clone, Copy)]
pub struct Request<'r> {
    pub method: &'r str,
    pub target: &'r str,
    pub authorization: Option<&'r str>,
    pub body: &'r [u8],
}

/// A Node's answer, for its HTTP server to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    /// How many seconds the asker is to stay away, sent as HTTP's `Retry-After`, when the Node has no room for it.
    pub retry_after: Option<u32>,
}

impl Response {
    /// An answer in plain text, for a refusal or a failure.
    pub fn text(status: u16, text: impl Into<String>) -> Response {
        Response {
            status,
            content_type: "text/plain; charset=utf-8",
            body: text.into().into_bytes(),
            retry_after: None,
        }
    }

    /// The answer of a Node with no room for a request, 503 with `Retry-After`, as an HTTP server gives it too when it
    /// has more requests under way than it takes (replication.md Section 3.5).
    pub fn come_back_later(seconds: u32) -> Response {
        Response {
            retry_after: Some(seconds),
            ..Response::text(
                503,
                format!("No room for the request now; come back after {seconds} seconds"),
            )
        }
    }

    /// A page of the feed, or "come back later" as [`Response::come_back_later`] answers it.
    pub fn feed(feed: &Feed) -> anyhow::Result<Response> {
        Ok(match feed {
            Feed::ComeBackLater { seconds } => Response::come_back_later(*seconds),
            _ => Response::json(feed)?,
        })
    }

    /// An answer in JSON.
    pub fn json(value: &impl serde::Serialize) -> anyhow::Result<Response> {
        Ok(Response {
            status: 200,
            content_type: "application/json",
            body: serde_json::to_vec(value).context("Unable to write the answer as JSON")?,
            retry_after: None,
        })
    }
}

/// What a request for a Node's changes asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangesRequest {
    pub domain: BruceId,
    pub generation: u32,
    pub after: u64,
    pub limit: usize,
    /// How many seconds the reader asks the Node to hold the request when it has nothing new: zero for none.
    pub wait: u32,
}

impl ChangesRequest {
    /// The request after the Cursor given, of the Domain given.
    pub fn after(domain: BruceId, cursor: &Cursor, limit: usize) -> ChangesRequest {
        ChangesRequest {
            domain,
            generation: cursor.generation,
            after: cursor.number,
            limit,
            wait: 0,
        }
    }

    /// The same request, asking the Node to hold it for up to the time given when it has nothing new, in whole
    /// seconds, rounded up.
    pub fn waiting(self, wait: std::time::Duration) -> ChangesRequest {
        let seconds = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
        ChangesRequest {
            wait: u32::try_from(seconds).unwrap_or(u32::MAX),
            ..self
        }
    }

    /// The target the request is sent to, its path and query.
    pub fn target(&self) -> String {
        let wait = if self.wait > 0 {
            format!("&wait={}", self.wait)
        } else {
            String::new()
        };
        format!(
            "{PREFIX}/{}/changes?generation={}&after={}&limit={}{wait}",
            self.domain.canonical(),
            self.generation,
            self.after,
            self.limit
        )
    }

    /// Reads a target as a request for changes, if its path is one; its query's fields may come in any order, and a
    /// limit missing or too large is the default or the largest.
    pub fn parse(target: &str) -> Option<anyhow::Result<ChangesRequest>> {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let domain = path.strip_prefix(PREFIX)?.strip_prefix('/')?.strip_suffix("/changes")?;
        Some(Self::read(domain, query))
    }

    fn read(domain: &str, query: &str) -> anyhow::Result<ChangesRequest> {
        let domain = BruceId::parse_str(domain).map_err(|error| anyhow!("{domain} is not a Domain's ID: {error:#}"))?;
        let (mut generation, mut after, mut limit, mut wait) = (None, None, None, None);
        for field in query.split('&').filter(|field| !field.is_empty()) {
            let (name, value) = field.split_once('=').unwrap_or((field, ""));
            match name {
                "generation" => generation = Some(value.parse().context("The generation is not a number")?),
                "after" => after = Some(value.parse().context("After is not a number")?),
                "limit" => limit = Some(value.parse::<usize>().context("The limit is not a number")?),
                "wait" => wait = Some(value.parse::<u32>().context("The wait is not a number of seconds")?),
                other => bail!("The query has a field {other}, which a request for changes does not"),
            }
        }
        Ok(ChangesRequest {
            domain,
            generation: generation.context("The query names no generation")?,
            after: after.context("The query names no number to start after")?,
            limit: limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE),
            wait: wait.unwrap_or(0),
        })
    }
}

/// What a request for a page of a Full Copy asks: the first page, with no token, or the page after the token given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRequest {
    pub domain: BruceId,
    pub token: Option<CopyToken>,
    pub limit: usize,
}

impl CopyRequest {
    /// The target the request is sent to, its path and query, the token written as Base64 (URL-safe) of its JSON.
    pub fn target(&self) -> anyhow::Result<String> {
        let mut target = format!("{PREFIX}/{}/copy?limit={}", self.domain.canonical(), self.limit);
        if let Some(token) = &self.token {
            let json = serde_json::to_vec(token).context("Unable to write the copy's token")?;
            target.push_str("&token=");
            target.push_str(&URL_SAFE_NO_PAD.encode(json));
        }
        Ok(target)
    }

    /// Reads a target as a request for a page of a Full Copy, if its path is one; a limit missing or too large is the
    /// default or the largest.
    pub fn parse(target: &str) -> Option<anyhow::Result<CopyRequest>> {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let domain = path.strip_prefix(PREFIX)?.strip_prefix('/')?.strip_suffix("/copy")?;
        Some(Self::read(domain, query))
    }

    fn read(domain: &str, query: &str) -> anyhow::Result<CopyRequest> {
        let domain = BruceId::parse_str(domain).map_err(|error| anyhow!("{domain} is not a Domain's ID: {error:#}"))?;
        let (mut token, mut limit) = (None, None);
        for field in query.split('&').filter(|field| !field.is_empty()) {
            let (name, value) = field.split_once('=').unwrap_or((field, ""));
            match name {
                "token" => {
                    let json = URL_SAFE_NO_PAD.decode(value).context("The token is not Base64")?;
                    token = Some(serde_json::from_slice(&json).context("The token is not a copy's")?);
                }
                "limit" => limit = Some(value.parse::<usize>().context("The limit is not a number")?),
                other => bail!("The query has a field {other}, which a request for a copy does not"),
            }
        }
        Ok(CopyRequest {
            domain,
            token,
            limit: limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE),
        })
    }
}

/// A joining Node's request for its first records (domains.md Section 2.7), `GET /bruce-db/v1/<Domain ID>/joining`,
/// signed by the Key the Owner's application admitted for it, and answered with [`crate::joining::JoiningRecords`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoiningRequest {
    pub domain: BruceId,
}

impl JoiningRequest {
    /// The target the request is sent to.
    pub fn target(&self) -> String {
        format!("{PREFIX}/{}/joining", self.domain.canonical())
    }

    /// Reads a target as a joining Node's request, if its path is one.
    pub fn parse(target: &str) -> Option<anyhow::Result<JoiningRequest>> {
        let (path, _) = target.split_once('?').unwrap_or((target, ""));
        let domain = path.strip_prefix(PREFIX)?.strip_prefix('/')?.strip_suffix("/joining")?;
        Some(
            BruceId::parse_str(domain)
                .map(|domain| JoiningRequest { domain })
                .map_err(|error| anyhow!("{domain} is not a Domain's ID: {error:#}")),
        )
    }
}

/// Reads a Trusted Node's answer to a joining Node's request for its first records.
pub fn read_joining(status: u16, body: &[u8]) -> anyhow::Result<crate::joining::JoiningRecords> {
    if status != 200 {
        bail!("The Node answered {status}: {}", String::from_utf8_lossy(body).trim());
    }
    serde_json::from_slice(body).context("The Node's answer is not a joining Node's records")
}

/// The bytes a request's signature covers: what it is, the method, the target and the signing time, a line each, and,
/// for a request with a body, the SHA-256 of the body, in hex, on a line of its own, so that the body cannot be changed
/// on the way either.
fn signed_bytes(method: &str, target: &str, time: &str, body: &[u8]) -> Vec<u8> {
    let mut text = format!("bruce-db request\n{method}\n{target}\n{time}");
    if !body.is_empty() {
        let digest: String = Sha256::digest(body).iter().map(|byte| format!("{byte:02x}")).collect();
        text.push('\n');
        text.push_str(&digest);
    }
    text.into_bytes()
}

/// The `Authorization` header of a request, with the body given, empty for a GET, signed at `now` by the asker's
/// signer.
pub fn authorization(
    signer: &dyn Signer,
    method: &str,
    target: &str,
    body: &[u8],
    now: Time,
) -> anyhow::Result<String> {
    let time = now.to_string();
    let signature = signer.sign(&signed_bytes(method, target, &time, body))?;
    Ok(format!(
        "{SCHEME} key=\"{}\", time=\"{time}\", signature=\"{}\"",
        signature.key().canonical(),
        STANDARD.encode(signature.value().as_slice())
    ))
}

/// The Principal a request was signed by, checked against the Keys the Node holds at its time `now`: the Key is
/// known, a current signing Key, and signed the method, the target, the body, if there is one, and a time within the
/// clock allowance of `now`.
pub fn authenticate(keys: &dyn Keys, request: &Request, now: Time) -> anyhow::Result<BruceId> {
    let header = request
        .authorization
        .context("The request is not signed; it needs an Authorization header")?;
    let fields = header
        .strip_prefix(SCHEME)
        .filter(|rest| rest.starts_with(' '))
        .with_context(|| format!("The Authorization header is not of the scheme {SCHEME}"))?;
    let (mut key, mut time, mut signature) = (None, None, None);
    for field in fields.split(',') {
        let (name, value) = field
            .trim()
            .split_once('=')
            .context("A field of the Authorization header has no value")?;
        let value = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .context("A field of the Authorization header is not quoted")?;
        match name {
            "key" => key = Some(value),
            "time" => time = Some(value),
            "signature" => signature = Some(value),
            other => bail!("The Authorization header has a field {other}, which it does not"),
        }
    }
    let key = BruceId::parse_str(key.context("The Authorization header names no Key")?)
        .map_err(|error| anyhow!("The Authorization header's Key is not an ID: {error:#}"))?;
    let time = time.context("The Authorization header has no time")?;
    let signed_at =
        Time::parse(time).map_err(|error| anyhow!("The Authorization header's time is not a time: {error}"))?;
    let value = STANDARD
        .decode(signature.context("The Authorization header has no signature")?)
        .context("The Authorization header's signature is not Base64")?;
    let gap = (signed_at.instant() - now.instant()).abs();
    ensure!(
        gap <= CLOCK_ALLOWANCE,
        "The request was signed at {signed_at}, {gap} from the Node's time {now}, more than the allowance"
    );
    let principal = *keys
        .key(&key)
        .with_context(|| format!("The Key {key} is not known"))?
        .principal();
    let signature = Signature::builder()
        .with_key(key)
        .with_value(Bytes::new(value))
        .build()
        .context("Unable to read the signature")?;
    verify(
        keys,
        &signed_bytes(request.method, request.target, time, request.body),
        &signature,
        &principal,
    )?;
    Ok(principal)
}

/// Reads a Node's answer to a request for its changes, with its `Retry-After`, if it had one: a page, or that the
/// Cursor is too far behind, or to come back later, or the Node's refusal, with what it said.
pub fn read_feed(status: u16, retry_after: Option<u32>, body: &[u8]) -> anyhow::Result<Feed> {
    if status == 503
        && let Some(seconds) = retry_after
    {
        return Ok(Feed::ComeBackLater { seconds });
    }
    if status != 200 {
        bail!("The Node answered {status}: {}", String::from_utf8_lossy(body).trim());
    }
    serde_json::from_slice(body).context("The Node's answer is not a page of its feed")
}

/// Reads a Node's answer to a request for a page of a Full Copy: a page, or that the copy has expired, or the Node's
/// refusal, with what it said.
pub fn read_copy(status: u16, body: &[u8]) -> anyhow::Result<CopyAnswer> {
    if status != 200 {
        bail!("The Node answered {status}: {}", String::from_utf8_lossy(body).trim());
    }
    serde_json::from_slice(body).context("The Node's answer is not a page of a Full Copy")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{Ed25519Signer, KeyMap, SUITE_1};
    use crate::records::{Key, KeyStatus, KeyUse};

    const READER: BruceId = BruceId::from_literal("Z-J70-010-200");
    const READER_KEY: BruceId = BruceId::from_literal("Z-J70-010-201");

    /// The reader's signer, and the Keys a Node holds, the reader's among them.
    fn reader() -> (Ed25519Signer, KeyMap) {
        let signer = Ed25519Signer::generate(READER_KEY).unwrap();
        let key = Key::builder()
            .with_id(READER_KEY)
            .with_principal(READER)
            .with_cipher_suite(SUITE_1)
            .with_use(KeyUse::Signing)
            .with_recovery(false)
            .with_public_key(signer.public_key())
            .with_status(KeyStatus::Current)
            .build()
            .unwrap();
        (signer, KeyMap([(READER_KEY, key)].into_iter().collect()))
    }

    fn at(time: &str) -> Time {
        Time::parse(time).unwrap()
    }

    #[test]
    fn a_request_for_changes_is_read_from_its_target() {
        let domain = BruceId::from_literal("Z-J70-000-000");
        let cursor = Cursor {
            node: READER,
            generation: 2,
            number: 1042,
        };
        let asked = ChangesRequest::after(domain, &cursor, 100);
        assert_eq!(ChangesRequest::parse(&asked.target()).unwrap().unwrap(), asked);
        let target = format!("{PREFIX}/{}/changes?after=5&generation=1", domain.canonical());
        let read = ChangesRequest::parse(&target).unwrap().unwrap();
        assert_eq!(
            (read.generation, read.after, read.limit),
            (1, 5, DEFAULT_PAGE),
            "any order, a default limit"
        );
        let target = format!(
            "{PREFIX}/{}/changes?generation=1&after=5&limit=99999",
            domain.canonical()
        );
        assert_eq!(ChangesRequest::parse(&target).unwrap().unwrap().limit, MAX_PAGE);
        assert!(ChangesRequest::parse("/elsewhere").is_none(), "not a bruce-db request");
        let target = format!("{PREFIX}/{}/changes?generation=1", domain.canonical());
        assert!(
            ChangesRequest::parse(&target).unwrap().is_err(),
            "no number to start after"
        );
    }

    #[test]
    fn a_request_for_a_copy_carries_its_token_unread() {
        let domain = BruceId::from_literal("Z-J70-000-000");
        let first = CopyRequest {
            domain,
            token: None,
            limit: 100,
        };
        assert_eq!(CopyRequest::parse(&first.target().unwrap()).unwrap().unwrap(), first);
        let next = CopyRequest {
            domain,
            token: Some(CopyToken {
                generation: 2,
                watermark: 18_204,
                security_context: READER,
                part: crate::node::Part::Sequences,
                listed: Some(READER),
                hash_key: "Z/data/Z".to_string(),
                after: "2026-12-19T10:00:00Z/a b&c=d".to_string(),
            }),
            limit: 100,
        };
        let target = next.target().unwrap();
        assert!(!target.contains(' ') && target.matches('&').count() == 1, "{target}");
        assert_eq!(CopyRequest::parse(&target).unwrap().unwrap(), next);
        assert!(ChangesRequest::parse(&target).is_none(), "not a request for changes");
        let target = format!("{PREFIX}/{}/copy?token=not-a-token", domain.canonical());
        assert!(CopyRequest::parse(&target).unwrap().is_err());
    }

    #[test]
    fn a_signed_request_names_its_principal_and_nothing_else_passes() {
        let (signer, keys) = reader();
        let target = "/bruce-db/v1/00000000000000000ZJ70000000/changes?generation=1&after=0&limit=10";
        let signed_at = at("2026-12-19T10:00:00Z");
        let header = authorization(&signer, "GET", target, &[], signed_at).unwrap();
        let request = |target, authorization| Request {
            method: "GET",
            target,
            authorization,
            body: &[],
        };
        let now = at("2026-12-19T10:00:30Z");
        assert_eq!(
            authenticate(&keys, &request(target, Some(&header)), now).unwrap(),
            READER
        );

        // A body is signed too: the same request with another body fails.
        let body = b"{\"offer\":1}";
        let posted = authorization(&signer, "POST", target, body, signed_at).unwrap();
        let post = |body: &'static [u8]| Request {
            method: "POST",
            target,
            authorization: Some(&posted),
            body,
        };
        assert_eq!(authenticate(&keys, &post(body), now).unwrap(), READER);
        assert!(authenticate(&keys, &post(b"{\"offer\":2}"), now).is_err());
        assert!(authenticate(&keys, &post(b""), now).is_err());

        // Not signed, signed for another target, or too long ago, it fails.
        assert!(authenticate(&keys, &request(target, None), now).is_err());
        let other = target.replace("after=0", "after=1");
        assert!(authenticate(&keys, &request(&other, Some(&header)), now).is_err());
        assert!(authenticate(&keys, &request(target, Some(&header)), at("2026-12-19T10:05:00Z")).is_err());
        // Nor does a Key the Node does not hold.
        assert!(authenticate(&KeyMap(Default::default()), &request(target, Some(&header)), now).is_err());
        // Nor a header which is not the scheme's.
        assert!(authenticate(&keys, &request(target, Some("Bearer abc")), now).is_err());
    }
}
