//! A Node's feed over HTTP on a computer (the `http` feature): a server, with tiny_http, which answers each request
//! with [`Node::handle`], and a client, with ureq, which fetches a peer's pages for [`Node::pull`] and [`Node::copy`].
//! Plain HTTP: the requests are signed (see [`crate::transport`]), and a household's Nodes talk on its own network.
//!
//! The server answers each request on a thread of its own, so that a request the Node holds until it has something to
//! serve ([`Node::changes_held`]) holds up no other, and answers "come back later", 503 with `Retry-After`, when it has
//! more under way than [`MAX_IN_FLIGHT`] (replication.md Section 3.5).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, anyhow};
use bruce_graphql::bruce_id::BruceId;

use crate::node::{CopyAnswer, CopyToken, Node};
use crate::record::Signer;
use crate::scalars::Time;
use crate::storage::{Cursor, Feed};
use crate::transport::{self, ChangesRequest, CopyRequest, Request};

/// How long the server waits for a request before it looks for a stop.
const STOP_CHECK: Duration = Duration::from_millis(100);

/// How long the client waits for a page, long enough for a device reading its card, beyond any time it asked the Node
/// to hold the request.
pub const PAGE_TIMEOUT: Duration = Duration::from_secs(60);

/// The most requests the server answers at once, those the Node holds among them, so that a flood of requests costs a
/// bounded number of threads; more are answered "come back later". It is more than the Node holds by default,
/// [`crate::node::DEFAULT_HELD`], so that requests held never leave no room for others.
pub const MAX_IN_FLIGHT: usize = 32;

/// A Node's HTTP server, bound to its address.
pub struct HttpServer {
    server: tiny_http::Server,
}

impl HttpServer {
    /// Binds the server to the address given, e.g. `0.0.0.0:8080`, or port 0 for any free port.
    pub fn bind(address: &str) -> anyhow::Result<HttpServer> {
        let server =
            tiny_http::Server::http(address).map_err(|error| anyhow!("Unable to listen on {address}: {error}"))?;
        Ok(HttpServer { server })
    }

    /// The address it is bound to, with the port it was given.
    pub fn address(&self) -> anyhow::Result<SocketAddr> {
        self.server
            .server_addr()
            .to_ip()
            .context("The server is not listening on an IP address")
    }

    /// Answers requests with the Node given, by the Node's store's clock, until `stop` is set, when it closes the Node
    /// ([`Node::close`]), so that the requests it holds are answered and the server can end.
    pub fn serve(&self, node: &Node, stop: &AtomicBool) {
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(STOP_CHECK);
                }
                if let Err(error) = node.close() {
                    log::warn!("Unable to close the Node: {error:#}");
                }
            });
            self.serve_with(
                |request| match node.now() {
                    Ok(now) => node.handle(request, now),
                    Err(error) => transport::Response::text(500, format!("{error:#}")),
                },
                stop,
            );
        });
    }

    /// Answers requests with the handler given, each on a thread of its own, up to [`MAX_IN_FLIGHT`] at once, until
    /// `stop` is set, and then waits for those under way: a host's own handler, which may answer a waiting machine's
    /// requests ([`crate::joining::Waiting::handle`]) as well as its Node's. A host whose handler holds requests closes
    /// its Node when it stops, so that this does not wait for them.
    pub fn serve_with(&self, handle: impl Fn(&Request) -> transport::Response + Sync, stop: &AtomicBool) {
        let in_flight = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            while !stop.load(Ordering::Relaxed) {
                let request = match self.server.recv_timeout(STOP_CHECK) {
                    Ok(Some(request)) => request,
                    Ok(None) => continue,
                    Err(error) => {
                        log::warn!("The Node's HTTP server could not receive a request: {error:#}");
                        continue;
                    }
                };
                if in_flight.load(Ordering::Relaxed) >= MAX_IN_FLIGHT {
                    respond(
                        request,
                        transport::Response::come_back_later(crate::node::COME_BACK_AFTER),
                    );
                    continue;
                }
                in_flight.fetch_add(1, Ordering::Relaxed);
                let (handle, in_flight) = (&handle, &in_flight);
                scope.spawn(move || {
                    answer(request, handle);
                    in_flight.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
    }
}

/// The largest body the server reads, far more than any request bruce-db makes, so that a request cannot make it hold
/// an unbounded one in memory.
pub const MAX_BODY: u64 = 1 << 20;

/// Answers a request with the handler given, after reading its body, if it has one.
fn answer(mut request: tiny_http::Request, handle: &impl Fn(&Request) -> transport::Response) {
    let mut body = Vec::new();
    if let Err(error) =
        std::io::Read::read_to_end(&mut std::io::Read::take(request.as_reader(), MAX_BODY + 1), &mut body)
    {
        respond(
            request,
            transport::Response::text(400, format!("Unable to read the body: {error:#}")),
        );
        return;
    }
    if body.len() as u64 > MAX_BODY {
        respond(
            request,
            transport::Response::text(413, format!("A body is at most {MAX_BODY} bytes")),
        );
        return;
    }
    let authorization = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Authorization"))
        .map(|header| header.value.as_str().to_string());
    let method = request.method().as_str().to_string();
    let target = request.url().to_string();
    let response = handle(&Request {
        method: &method,
        target: &target,
        authorization: authorization.as_deref(),
        body: &body,
    });
    respond(request, response);
}

/// Sends a Node's answer as HTTP, with its `Retry-After`, if it has one.
fn respond(request: tiny_http::Request, response: transport::Response) {
    let target = request.url().to_string();
    let content_type =
        tiny_http::Header::from_bytes("Content-Type", response.content_type).expect("a content type is a valid header");
    let mut answer = tiny_http::Response::from_data(response.body)
        .with_status_code(response.status)
        .with_header(content_type);
    if let Some(seconds) = response.retry_after {
        answer = answer.with_header(
            tiny_http::Header::from_bytes("Retry-After", seconds.to_string()).expect("a number is a valid header"),
        );
    }
    if let Err(error) = request.respond(answer) {
        log::warn!("The Node's HTTP server could not answer {target}: {error:#}");
    }
}

/// A fetcher of a peer's pages for [`Node::pull`]: each request signed by `signer`, the reader's Key's, at the time
/// `clock` gives, and sent to the peer at `base`, e.g. `http://192.168.4.84:8080`.
pub fn fetcher<'s>(
    base: &str,
    domain: BruceId,
    signer: &'s dyn Signer,
    limit: usize,
    clock: impl Fn() -> anyhow::Result<Time> + 's,
) -> impl FnMut(&Cursor) -> anyhow::Result<Feed> + 's {
    waiting_fetcher(base, domain, signer, limit, Duration::ZERO, clock)
}

/// A fetcher as [`fetcher`] is, which asks the peer to hold each request for up to `wait` when it has nothing new, as
/// the reader's [`crate::node::Pace`] says.
pub fn waiting_fetcher<'s>(
    base: &str,
    domain: BruceId,
    signer: &'s dyn Signer,
    limit: usize,
    wait: Duration,
    clock: impl Fn() -> anyhow::Result<Time> + 's,
) -> impl FnMut(&Cursor) -> anyhow::Result<Feed> + 's {
    let client = Client::with_timeout(base, signer, clock, PAGE_TIMEOUT + wait);
    move |cursor| {
        let request = ChangesRequest::after(domain, cursor, limit).waiting(wait);
        let (status, retry_after, body) = client.get(&request.target())?;
        transport::read_feed(status, retry_after, &body)
    }
}

/// A fetcher of the pages of a peer's Full Copy for [`Node::copy`], each request signed as [`fetcher`]'s are.
pub fn copier<'s>(
    base: &str,
    domain: BruceId,
    signer: &'s dyn Signer,
    limit: usize,
    clock: impl Fn() -> anyhow::Result<Time> + 's,
) -> impl FnMut(Option<&CopyToken>) -> anyhow::Result<CopyAnswer> + 's {
    let client = Client::new(base, signer, clock);
    move |token| {
        let target = CopyRequest {
            domain,
            token: token.cloned(),
            limit,
        }
        .target()?;
        let (status, _, body) = client.get(&target)?;
        transport::read_copy(status, &body)
    }
}

/// Fetches a joining Node's first records from a Trusted Node at `base`, the request signed by the Key the Owner's
/// application admitted for it (domains.md Section 2.7).
pub fn fetch_joining(
    base: &str,
    domain: BruceId,
    signer: &dyn Signer,
    clock: impl Fn() -> anyhow::Result<Time>,
) -> anyhow::Result<crate::joining::JoiningRecords> {
    let client = Client::new(base, signer, clock);
    let (status, _, body) = client.get(&transport::JoiningRequest { domain }.target())?;
    transport::read_joining(status, &body)
}

/// The Owner's application's client of a machine waiting to join, at `base`, e.g. `http://192.168.4.84:8080`, whose
/// requests are unsigned, since the machine has no Domain yet, but for a cancellation, which the Owner signs: what is
/// trusted is the code the Owner checks.
pub struct WaitingClient {
    base: String,
    agent: ureq::Agent,
}

impl WaitingClient {
    /// A client of the machine at `base`.
    pub fn new(base: &str) -> WaitingClient {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        WaitingClient {
            base: base.trim_end_matches('/').to_string(),
            agent,
        }
    }

    /// The base of its address.
    pub fn base(&self) -> &str {
        &self.base
    }

    fn get(&self, target: &str) -> anyhow::Result<(u16, Vec<u8>)> {
        let url = format!("{}{target}", self.base);
        let mut response = self
            .agent
            .get(&url)
            .call()
            .with_context(|| format!("Unable to reach {url}"))?;
        let body = response
            .body_mut()
            .read_to_vec()
            .with_context(|| format!("Unable to read the answer from {url}"))?;
        Ok((response.status().as_u16(), body))
    }

    fn post(&self, target: &str, body: &[u8], authorization: Option<&str>) -> anyhow::Result<(u16, Vec<u8>)> {
        let url = format!("{}{target}", self.base);
        let mut request = self.agent.post(&url).header("Content-Type", "application/json");
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
        }
        let response = request.send(body).with_context(|| format!("Unable to reach {url}"))?;
        let (status, _, body) = read_answer(response, &url)?;
        Ok((status, body))
    }

    fn json<T: serde::de::DeserializeOwned>(&self, target: &str) -> anyhow::Result<T> {
        let (status, body) = self.get(target)?;
        anyhow::ensure!(
            status == 200,
            "The machine answered {status}: {}",
            String::from_utf8_lossy(&body).trim()
        );
        serde_json::from_slice(&body).with_context(|| format!("The machine's answer to {target} does not parse"))
    }

    /// What the machine tells of itself, from which its code is made.
    pub fn hello(&self) -> anyhow::Result<crate::joining::Hello> {
        self.json(crate::joining::JOIN)
    }

    /// Offers the machine, which said `hello`, its Domain, and gives the code it now shows, made from its key, the
    /// nonce it reveals and the offer as sent; it then waits for its user to confirm.
    pub fn offer(&self, hello: &crate::joining::Hello, offer: &crate::joining::Offer) -> anyhow::Result<String> {
        let bytes = serde_json::to_vec(offer).context("Unable to write the offer")?;
        let (status, body) = self.post(&format!("{}/offer", crate::joining::JOIN), &bytes, None)?;
        anyhow::ensure!(
            status == 202,
            "The machine refused the offer, {status}: {}",
            String::from_utf8_lossy(&body).trim()
        );
        let revealed: crate::joining::Revealed =
            serde_json::from_slice(&body).context("The machine's answer to the offer does not parse")?;
        hello.code(&revealed, &bytes)
    }

    /// Where the machine has got to.
    pub fn progress(&self) -> anyhow::Result<crate::joining::Progress> {
        self.json(&format!("{}/progress", crate::joining::JOIN))
    }

    /// Tells the machine to forget the Owner's offer, so that it waits again: signed by the Owner's Key, which the
    /// offer named, at the time `now`, so that nobody else can.
    pub fn forget(&self, owner_signer: &dyn Signer, now: Time) -> anyhow::Result<()> {
        let target = format!("{}/forget", crate::joining::JOIN);
        let authorization = transport::authorization(owner_signer, "POST", &target, &[], now)?;
        let (status, body) = self.post(&target, &[], Some(&authorization))?;
        anyhow::ensure!(
            status == 200,
            "The machine answered {status}: {}",
            String::from_utf8_lossy(&body).trim()
        );
        Ok(())
    }
}

/// A client of one peer, which signs each request it sends.
struct Client<'s, C> {
    base: String,
    agent: ureq::Agent,
    signer: &'s dyn Signer,
    clock: C,
}

impl<'s, C: Fn() -> anyhow::Result<Time> + 's> Client<'s, C> {
    fn new(base: &str, signer: &'s dyn Signer, clock: C) -> Self {
        Self::with_timeout(base, signer, clock, PAGE_TIMEOUT)
    }

    fn with_timeout(base: &str, signer: &'s dyn Signer, clock: C, timeout: Duration) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
            .build()
            .into();
        Client {
            base: base.trim_end_matches('/').to_string(),
            agent,
            signer,
            clock,
        }
    }

    /// Sends a GET of the target given, signed at the clock's time, and gives the status, the `Retry-After` in seconds,
    /// if there was one, and the body of the answer.
    fn get(&self, target: &str) -> anyhow::Result<(u16, Option<u32>, Vec<u8>)> {
        let authorization = transport::authorization(self.signer, "GET", target, &[], (self.clock)()?)?;
        let url = format!("{}{target}", self.base);
        let response = self
            .agent
            .get(&url)
            .header("Authorization", &authorization)
            .call()
            .with_context(|| format!("Unable to fetch {url}"))?;
        read_answer(response, &url)
    }
}

/// The status, the `Retry-After` in seconds, if there was one, and the body of an answer.
fn read_answer(
    mut response: ureq::http::Response<ureq::Body>,
    url: &str,
) -> anyhow::Result<(u16, Option<u32>, Vec<u8>)> {
    let retry_after = response
        .headers()
        .get("Retry-After")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok());
    let body = response
        .body_mut()
        .read_to_vec()
        .with_context(|| format!("Unable to read the answer from {url}"))?;
    Ok((response.status().as_u16(), retry_after, body))
}
