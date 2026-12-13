//! How a command finds the running server of a database.
//!
//! The server listens on the Unix socket `<db>.sock`. Both sides derive that
//! path from the database path, so they agree on it with no configuration. A
//! connection carries one request line and one reply line. The only request is
//! `status`, answered with a [`ServerStatus`] as JSON; any other request is
//! answered with `{"error":"unknown request"}`. A request is read up to 64
//! bytes, a reply up to 4096 bytes without its newline, and each side gives an
//! exchange 2 seconds.
//!
//! A server owns the socket through an exclusive lock on `<db>.sock.lock`,
//! held from [`Claim::acquire`] until [`Bound`] drops, so one database has at
//! most one server. The kernel releases the lock when the process dies for any
//! reason, so a socket found by the holder of the lock belongs to a dead server
//! and is safe to replace. The lock file is never removed: removing it would
//! let two processes lock two different files of the same name.
//!
//! A server goes through these steps in order:
//!
//! 1. [`Claim::acquire`], before it does anything only one server may do.
//! 2. Bind the tool's own listeners, so that their addresses are known.
//! 3. [`Claim::bind`], then [`Bound::answerer`] with those addresses.
//! 4. Spawn [`Answerer::run`].
//! 5. Drop [`Bound`] last, after the tool's listeners have stopped.

use std::{
    convert::Infallible,
    ffi::OsString,
    fs::{self, File, TryLockError},
    io::{self, ErrorKind, Read, Write},
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use belay_core::{
    Categorize, Category, ErrorBody, Render, Report, ServerReport, Status, Style, Warning,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

const STATUS_REQUEST: &[u8] = b"status";
const UNKNOWN_REQUEST_REPLY: &[u8] = b"{\"error\":\"unknown request\"}\n";
const MAX_REQUEST_BYTES: u64 = 64;
/// The longest reply, not counting its newline.
const MAX_REPLY_BYTES: usize = 4096;
const TOO_LONG: &str = "longer than 4096 bytes";
const TIMEOUT: Duration = Duration::from_secs(2);
/// How long the server waits after a failed `accept`.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// What a running server says about itself. It is one flat JSON object: the
/// fields of `app` sit beside `version` and `pid`.
///
/// `T` must serialize as a map (a struct or a map) and must have no `version`
/// or `pid` field. A reader that knows only the fields of `T` can deserialize a
/// reply as `T`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus<T> {
    /// The version of the server. `None` when its reply does not name one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The process id of the server. `None` when its reply does not name one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// The tool's own fields, such as where its listeners are.
    #[serde(flatten)]
    pub app: T,
}

impl<T> ServerStatus<T> {
    /// The status of this process, serving at `version`.
    pub fn current(version: &str, app: T) -> ServerStatus<T> {
        ServerStatus {
            version: Some(version.to_owned()),
            pid: Some(std::process::id()),
            app,
        }
    }
}

/// The text form of a tool's own status fields, for printing a
/// [`ServerStatus<T>`] as a command result (`T: StatusText`).
pub trait StatusText {
    /// What `status` prints in the text format, such as the URL of the server.
    fn text(&self) -> String;
}

impl<T> Report for ServerStatus<T> {
    fn status(&self) -> Status {
        Status::Done
    }

    fn warnings(&self) -> &[Warning] {
        &[]
    }
}

/// The JSON form is the status itself; the text form is `T`'s.
impl<T: Serialize + StatusText> Render for ServerStatus<T> {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        self.app.text()
    }
}

/// Why a server could not be started, or could not be asked for its status.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The lock file cannot be opened or locked.
    #[error("cannot lock {}", path.display())]
    Lock {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// Another server holds the lock of `db`. `holder` is its status, or `None`
    /// when it did not give one.
    #[error("a server is already serving {}", db.display())]
    AlreadyServing {
        db: PathBuf,
        holder: Option<Box<ServerStatus<Map<String, Value>>>>,
    },
    /// The socket cannot be set up.
    #[error("cannot listen on {}", path.display())]
    Listen {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// The exchange with the server failed or took too long.
    #[error("cannot ask the server at {}", path.display())]
    Query {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    /// A reply is too long or is not a status: one that arrived, or one that
    /// [`Bound::answerer`] was asked to send.
    #[error("bad reply from {}: {reason}", path.display())]
    Reply { path: PathBuf, reason: String },
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::AlreadyServing { .. } => Category::Failure,
            Self::Lock { .. } | Self::Listen { .. } | Self::Query { .. } | Self::Reply { .. } => {
                Category::Storage
            }
        }
    }
}

/// The exclusive right to serve one database. Dropping it releases the lock
/// and leaves the socket path alone.
#[derive(Debug)]
pub struct Claim {
    socket: PathBuf,
    /// Held open for its lock.
    _lock: File,
}

impl Claim {
    /// Takes the lock of the database at `db` without waiting for it. The
    /// directory of `db` must exist; `db` itself need not.
    ///
    /// When another server holds the lock, this asks it for its status to
    /// report [`Error::AlreadyServing`], so it can block as long as [`query`]
    /// does.
    pub fn acquire(db: &Path) -> Result<Claim, Error> {
        let socket = socket_path(db);
        let lock_path = with_suffix(&socket, ".lock");
        let failed = |source| Error::Lock {
            path: lock_path.clone(),
            source,
        };
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(failed)?;
        match lock.try_lock() {
            Ok(()) => Ok(Claim {
                socket,
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => Err(Error::AlreadyServing {
                db: db.to_path_buf(),
                holder: query(db).ok().flatten().map(Box::new),
            }),
            Err(TryLockError::Error(source)) => Err(failed(source)),
        }
    }

    /// Binds the socket, for this user only. A socket already there is replaced.
    /// Anything else at the path is left alone, and binding fails.
    ///
    /// Clients can connect from here on. They wait until [`Answerer::run`]
    /// accepts them, or until they give up.
    pub fn bind(self) -> Result<Bound, Error> {
        let path = self.socket.clone();
        let failed = |source| Error::Listen {
            path: path.clone(),
            source,
        };
        match fs::symlink_metadata(&path) {
            Ok(found) if found.file_type().is_socket() => {
                fs::remove_file(&path).map_err(failed)?;
            }
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(failed(error)),
        }
        let listener = UnixListener::bind(&path).map_err(failed)?;
        // From here a failure drops `bound`, which removes the new socket.
        let bound = Bound {
            listener,
            claim: self,
        };
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(failed)?;
        bound.listener.set_nonblocking(true).map_err(failed)?;
        Ok(bound)
    }
}

/// A claimed and bound socket. Dropping it removes the socket, then releases
/// the lock. Keep it for as long as the server serves: an [`Answerer`] does not
/// keep it alive.
#[derive(Debug)]
pub struct Bound {
    // Declared before `claim`, so the listener closes before the lock opens.
    listener: UnixListener,
    claim: Claim,
}

impl Bound {
    /// Prepares to answer with `status`, which is serialized here, once. A
    /// status that cannot be serialized or is longer than 4096 bytes is
    /// [`Error::Reply`].
    pub fn answerer<T: Serialize>(&self, status: &ServerStatus<T>) -> Result<Answerer, Error> {
        let path = &self.claim.socket;
        let bad = |reason: String| Error::Reply {
            path: path.clone(),
            reason,
        };
        let mut reply = serde_json::to_vec(status).map_err(|error| bad(error.to_string()))?;
        if reply.len() > MAX_REPLY_BYTES {
            return Err(bad(TOO_LONG.to_owned()));
        }
        reply.push(b'\n');
        let listener = self.listener.try_clone().map_err(|source| Error::Listen {
            path: path.clone(),
            source,
        })?;
        Ok(Answerer {
            socket: path.clone(),
            listener,
            reply: reply.into(),
        })
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let socket = &self.claim.socket;
        if fs::symlink_metadata(socket).is_ok_and(|found| found.file_type().is_socket()) {
            // A socket left behind is replaced by the next server.
            let _ = fs::remove_file(socket);
        }
    }
}

/// The part of a server that answers status requests.
#[derive(Debug)]
pub struct Answerer {
    socket: PathBuf,
    listener: UnixListener,
    reply: Arc<[u8]>,
}

impl Answerer {
    /// Answers requests until the future is dropped, each connection in its own
    /// task. The only error is [`Error::Listen`], before the first request.
    ///
    /// # Panics
    ///
    /// The `tokio` runtime that polls the future must have IO and time enabled.
    pub async fn run(self) -> Result<Infallible, Error> {
        let listener =
            tokio::net::UnixListener::from_std(self.listener).map_err(|source| Error::Listen {
                path: self.socket,
                source,
            })?;
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let status = Arc::clone(&self.reply);
                    tokio::spawn(async move {
                        // A client that stalls or hangs up only loses its answer.
                        let _ = tokio::time::timeout(TIMEOUT, answer(stream, &status)).await;
                    });
                }
                // Accept fails transiently (out of descriptors); do not spin.
                Err(_) => tokio::time::sleep(ACCEPT_RETRY).await,
            }
        }
    }
}

async fn answer(mut stream: tokio::net::UnixStream, status: &[u8]) -> io::Result<()> {
    let mut request = Vec::new();
    tokio::io::BufReader::new((&mut stream).take(MAX_REQUEST_BYTES))
        .read_until(b'\n', &mut request)
        .await?;
    let reply = if request.trim_ascii_end() == STATUS_REQUEST {
        status
    } else {
        UNKNOWN_REQUEST_REPLY
    };
    stream.write_all(reply).await?;
    stream.shutdown().await
}

/// Asks the server of the database at `db` for its status, blocking for at
/// most about 2 seconds. `Ok(None)` means no server is running: there is no
/// socket, nothing listens on it, or its path is too long to have been bound.
pub fn query<T: DeserializeOwned>(db: &Path) -> Result<Option<ServerStatus<T>>, Error> {
    let path = socket_path(db);
    let failed = |source| Error::Query {
        path: path.clone(),
        source,
    };
    let stream = match UnixStream::connect(&path) {
        Ok(stream) => stream,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound
                    | ErrorKind::NotADirectory
                    | ErrorKind::ConnectionRefused
                    | ErrorKind::InvalidInput
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(failed(error)),
    };
    let received = exchange(stream).map_err(failed)?;
    let bad = |reason: String| Error::Reply {
        path: path.clone(),
        reason,
    };
    let line = match received.iter().position(|&byte| byte == b'\n') {
        Some(end) => &received[..end],
        None if received.len() > MAX_REPLY_BYTES => return Err(bad(TOO_LONG.to_owned())),
        None => &received,
    };
    serde_json::from_slice(line)
        .map(Some)
        .map_err(|error| bad(error.to_string()))
}

/// Sends the status request and returns what comes back, up to the first
/// newline, the end of the stream or one byte more than the longest reply.
///
/// [`TIMEOUT`] bounds the whole exchange. A timeout for each read alone would
/// let a server that sends one byte at a time hold the caller for hours.
fn exchange(mut stream: UnixStream) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + TIMEOUT;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.write_all(&[STATUS_REQUEST, b"\n"].concat())?;
    let mut received = [0; MAX_REPLY_BYTES + 1];
    let mut length = 0;
    while length < received.len() && !received[..length].contains(&b'\n') {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        match stream.set_read_timeout(Some(left)) {
            // BSD systems, macOS among them, can refuse an option with this
            // error once the socket is shut down, as after a server that has
            // replied and closed. The reply may still be waiting to be read.
            // `left` is not zero, so the kind has no other source here.
            Err(error) if error.kind() == ErrorKind::InvalidInput => {}
            other => other?,
        }
        match stream.read(&mut received[length..]) {
            Ok(0) => break,
            Ok(count) => length += count,
            // A read that timed out: the deadline check above reports it.
            Err(error)
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(received[..length].to_vec())
}

/// The server of the database at `db` as diagnostics show it. `address` reads
/// where the server can be reached from the tool's fields. Blocks as [`query`]
/// does.
pub fn report<T: DeserializeOwned>(db: &Path, address: impl Fn(&T) -> String) -> ServerReport {
    match query::<T>(db) {
        Ok(None) => ServerReport::NotRunning,
        Ok(Some(status)) => ServerReport::Running {
            address: address(&status.app),
            version: status.version,
            pid: status.pid,
        },
        Err(error) => ServerReport::Unreachable {
            problem: ErrorBody::new(&error).message,
        },
    }
}

/// The socket of the server for the database at `db`.
fn socket_path(db: &Path) -> PathBuf {
    with_suffix(db, ".sock")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}
