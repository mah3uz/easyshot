use super::{Error, Source};
use std::io::Read;
use std::sync::mpsc::SyncSender;
use std::time::Duration;
use ureq::http::Response;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, DefaultConnector, NextTimeout, Transport,
};
use ureq::{Agent, Body};

const PIECE: usize = 64 * 1024;

#[derive(Debug, Clone, Copy)]
pub(super) struct Rules {
    pub(super) https_only: bool,
    pub(super) longest_silence: Duration,
}

impl Rules {
    pub(super) const REAL: Rules = Rules {
        https_only: true,
        longest_silence: Duration::from_secs(30),
    };
}

pub(super) enum Piece {
    FromStart,
    Bytes(Vec<u8>),
}

pub(super) fn fetch(
    source: &Source,
    rules: Rules,
    have: u64,
    send: &SyncSender<Result<Piece, Error>>,
) -> Result<(), Error> {
    let agent = agent(rules);
    let mut response = get(&agent, source.url, have)?;
    let continued = continues(&response, have, source.size);
    if !continued {
        if have > 0 && matches!(response.status().as_u16(), 206 | 416) {
            response = get(&agent, source.url, 0)?;
        }
        if response.status() != 200 {
            return Err(Error::Server(format!("HTTP {}", response.status())));
        }
        let length = response.body().content_length();
        if length.is_some_and(|length| length != source.size) {
            return Err(Error::WrongHash);
        }
        if send.send(Ok(Piece::FromStart)).is_err() {
            return Ok(());
        }
    }
    let mut body = response.into_body().into_reader();
    loop {
        let mut bytes = vec![0; PIECE];
        let read = body
            .read(&mut bytes)
            .map_err(|e| Error::Offline(e.to_string()))?;
        bytes.truncate(read);
        if read == 0 || send.send(Ok(Piece::Bytes(bytes))).is_err() {
            return Ok(());
        }
    }
}

fn get(agent: &Agent, url: &str, from: u64) -> Result<Response<Body>, Error> {
    let mut request = agent.get(url).header("Accept-Encoding", "identity");
    if from > 0 {
        request = request.header("Range", format!("bytes={from}-"));
    }
    request.call().map_err(|e| match e {
        ureq::Error::RequireHttpsOnly(_)
        | ureq::Error::TooManyRedirects
        | ureq::Error::RedirectFailed
        | ureq::Error::BadUri(_)
        | ureq::Error::Http(_)
        | ureq::Error::Protocol(_) => Error::Server(e.to_string()),
        _ => Error::Offline(e.to_string()),
    })
}

fn continues(response: &Response<Body>, have: u64, size: u64) -> bool {
    let expected = format!("bytes {have}-{}/{size}", size - 1);
    have > 0
        && response.status() == 206
        && response
            .headers()
            .get("Content-Range")
            .is_some_and(|range| range.as_bytes() == expected.as_bytes())
}

fn agent(rules: Rules) -> Agent {
    let config = Agent::config_builder()
        .https_only(rules.https_only)
        .http_status_as_error(false)
        .timeout_resolve(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_send_request(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build();
    let connector = DefaultConnector::default().chain(Patience(rules.longest_silence));
    Agent::with_parts(config, connector, DefaultResolver::default())
}

// ureq limits only the whole body, and a slow line may take hours over that.
#[derive(Debug)]
struct Patience(Duration);

impl Connector<Box<dyn Transport>> for Patience {
    type Out = Patient;

    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<Box<dyn Transport>>,
    ) -> Result<Option<Patient>, ureq::Error> {
        Ok(chained.map(|inner| Patient {
            inner,
            longest_silence: self.0,
        }))
    }
}

#[derive(Debug)]
struct Patient {
    inner: Box<dyn Transport>,
    longest_silence: Duration,
}

impl Transport for Patient {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.inner.transmit_output(amount, timeout)
    }

    fn await_input(&mut self, mut timeout: NextTimeout) -> Result<bool, ureq::Error> {
        timeout.after = timeout.after.min(self.longest_silence.into());
        self.inner.await_input(timeout)
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}
