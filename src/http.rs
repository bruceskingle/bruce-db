//! A Node's feed over HTTP on a computer (the `http` feature): a server, with tiny_http, which answers each request
//! with [`Node::handle`], and a client, with ureq, which fetches a peer's pages for [`Node::pull`] and [`Node::copy`].
//! Plain HTTP: the requests are signed (see [`crate::transport`]), and a household's Nodes talk on its own network.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// How long the client waits for a page, long enough for a device reading its card.
pub const PAGE_TIMEOUT: Duration = Duration::from_secs(60);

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

    /// Answers requests with the Node given, one at a time, by the Node's store's clock, until `stop` is set.
    pub fn serve(&self, node: &Node, stop: &AtomicBool) {
        self.serve_with(
            |request| match node.now() {
                Ok(now) => node.handle(request, now),
                Err(error) => transport::Response::text(500, format!("{error:#}")),
            },
            stop,
        );
    }

    /// Answers requests with the handler given, one at a time, until `stop` is set: a host's own, which may answer a
    /// waiting machine's requests ([`crate::joining::Waiting::handle`]) as well as its Node's.
    pub fn serve_with(&self, handle: impl Fn(&Request) -> transport::Response, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            let request = match self.server.recv_timeout(STOP_CHECK) {
                Ok(Some(request)) => request,
                Ok(None) => continue,
                Err(error) => {
                    log::warn!("The Node's HTTP server could not receive a request: {error:#}");
                    continue;
                }
            };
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
            });
            let content_type = tiny_http::Header::from_bytes("Content-Type", response.content_type)
                .expect("a content type is a valid header");
            let answer = tiny_http::Response::from_data(response.body)
                .with_status_code(response.status)
                .with_header(content_type);
            if let Err(error) = request.respond(answer) {
                log::warn!("The Node's HTTP server could not answer {target}: {error:#}");
            }
        }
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
    let client = Client::new(base, signer, clock);
    move |cursor| {
        let (status, body) = client.get(&ChangesRequest::after(domain, cursor, limit).target())?;
        transport::read_feed(status, &body)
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
        let (status, body) = client.get(&target)?;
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
    let (status, body) = client.get(&transport::JoiningRequest { domain }.target())?;
    transport::read_joining(status, &body)
}

/// The Owner's application's client of a machine waiting to join, at `base`, e.g. `http://192.168.4.84:8080`, whose
/// requests are unsigned, since the machine has no Domain yet: what is trusted is the code the Owner checks.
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

    /// Tells the machine its Domain; it then waits for its user to confirm.
    pub fn offer(&self, offer: &crate::joining::Offer) -> anyhow::Result<()> {
        let (status, body) = self.get(&crate::joining::offer_target(offer)?)?;
        anyhow::ensure!(
            status == 202,
            "The machine refused the offer, {status}: {}",
            String::from_utf8_lossy(&body).trim()
        );
        Ok(())
    }

    /// Where the machine has got to.
    pub fn progress(&self) -> anyhow::Result<crate::joining::Progress> {
        self.json(&format!("{}/progress", crate::joining::JOIN))
    }

    /// Tells the machine to forget an offer, so that it waits again.
    pub fn forget(&self) -> anyhow::Result<()> {
        let (status, body) = self.get(&format!("{}/forget", crate::joining::JOIN))?;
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
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(PAGE_TIMEOUT))
            .build()
            .into();
        Client {
            base: base.trim_end_matches('/').to_string(),
            agent,
            signer,
            clock,
        }
    }

    /// Sends a GET of the target given, signed at the clock's time, and gives the status and the body of the answer.
    fn get(&self, target: &str) -> anyhow::Result<(u16, Vec<u8>)> {
        let authorization = transport::authorization(self.signer, "GET", target, (self.clock)()?)?;
        let url = format!("{}{target}", self.base);
        let mut response = self
            .agent
            .get(&url)
            .header("Authorization", &authorization)
            .call()
            .with_context(|| format!("Unable to fetch {url}"))?;
        let body = response
            .body_mut()
            .read_to_vec()
            .with_context(|| format!("Unable to read the answer from {url}"))?;
        Ok((response.status().as_u16(), body))
    }
}
