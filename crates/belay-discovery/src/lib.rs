//! How a command finds the running server of a database.
//!
//! The server listens on the Unix socket `<file>.sock`, where `<file>` is the
//! database path with symbolic links to the database followed (see
//! [`belay_core::follow_links`]). Both sides derive that path from the database
//! path, so they agree on it with no configuration, also when one of them was
//! given a link. A connection carries one request line and one reply line. The
//! only request is `status`, answered with a [`ServerStatus`] as JSON; any
//! other request is answered with `{"error":"unknown request"}`. A request is
//! read up to 64 bytes, a reply up to 4096 bytes without its newline, and each
//! side gives an exchange 2 seconds.
//!
//! A server owns the socket through an exclusive lock on `<file>.sock.lock`,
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
    io::{self, ErrorKind},
    os::unix::{
        fs::{FileTypeExt, PermissionsExt},
        net::UnixListener,
    },
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use belay_core::{
    Categorize, Category, ErrorBody, Render, Report, ServerReport, Status, Style, Warning,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

const STATUS_REQUEST: &[u8] = b"status";
const UNKNOWN_REQUEST_REPLY: &[u8] = b"{\"error\":\"unknown request\"}\n";
const MAX_REQUEST_BYTES: u64 = 64;
/// The longest reply, not counting its newline.
const MAX_REPLY_BYTES: usize = 4096;
const TOO_LONG: &str = "longer than 4096 bytes";
const TIMEOUT: Duration = Duration::from_secs(2);
/// How long a client waits before it connects again to a server whose queue of
/// waiting connections is full.
const CONNECT_RETRY: Duration = Duration::from_millis(10);
/// How long a client waits before its second try, so that a server that is
/// stopping can remove its socket.
const RECONNECT_PAUSE: Duration = Duration::from_millis(50);
/// How long [`Claim::acquire`] waits for a query to let go of the lock.
const PROBE_RETRY: Duration = Duration::from_millis(1);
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
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(failed)?;
        if take(&lock).map_err(failed)? {
            Ok(Claim {
                socket,
                _lock: lock,
            })
        } else {
            Err(Error::AlreadyServing {
                db: db.to_path_buf(),
                // The socket of the lock just tried, even if a link has been
                // repointed since.
                holder: query_socket(&socket).ok().flatten().map(Box::new),
            })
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

async fn answer(mut stream: UnixStream, status: &[u8]) -> io::Result<()> {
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

/// Takes the lock of a server without waiting for another server to drop it.
/// `false` means another server holds it.
///
/// A query holds the lock shared for an instant, to learn whether a server
/// holds it. Only a server holds it exclusively, so a lock that can be shared
/// is one to try again.
fn take(lock: &File) -> io::Result<bool> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(true),
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(error)) => return Err(error),
        }
        match lock.try_lock_shared() {
            Ok(()) => lock.unlock()?,
            Err(TryLockError::WouldBlock) => return Ok(false),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(PROBE_RETRY);
    }
}

/// Whether a server holds the lock beside `socket`.
fn claimed(socket: &Path) -> io::Result<bool> {
    let lock = match File::open(with_suffix(socket, ".lock")) {
        Ok(lock) => lock,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    // Dropping the file releases a lock that was granted.
    match lock.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Asks the server of the database at `db` for its status, blocking for at
/// most about 2 seconds, connecting included. It may be called from inside a
/// `tokio` runtime or outside one, and blocks the calling thread either way.
///
/// `Ok(None)` means no server is running: there is no socket, its path is too
/// long to have been bound, or nothing listens on it and no server holds the
/// lock. A server that holds the lock and refuses or does not take the
/// connection is [`Error::Query`], and so is one that closes the connection
/// without answering. A query that is cut off or refused like this, as by a
/// server that is stopping, is tried once more within the same 2 seconds.
pub fn query<T: DeserializeOwned>(db: &Path) -> Result<Option<ServerStatus<T>>, Error> {
    query_socket(&socket_path(db))
}

fn query_socket<T: DeserializeOwned>(path: &Path) -> Result<Option<ServerStatus<T>>, Error> {
    let received = converse(path).map_err(|source| Error::Query {
        path: path.to_path_buf(),
        source,
    })?;
    let Some(received) = received else {
        return Ok(None);
    };
    let bad = |reason: String| Error::Reply {
        path: path.to_path_buf(),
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

/// Holds one exchange with the server at `path`: what it sends back, or `None`
/// when no server is running.
///
/// [`TIMEOUT`] bounds all of it, connecting included. A timeout for each read
/// alone would let a server that sends one byte at a time hold the caller for
/// hours. The exchange runs on a runtime and a thread of its own, because a
/// caller may already be inside a runtime, which cannot be blocked on again.
fn converse(path: &Path) -> io::Result<Option<Vec<u8>>> {
    thread::scope(|scope| {
        let exchange = thread::Builder::new().spawn_scoped(scope, || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .enable_time()
                .build()?;
            runtime.block_on(async {
                tokio::time::timeout(TIMEOUT, exchange(path))
                    .await
                    .unwrap_or_else(|_| Err(ErrorKind::TimedOut.into()))
            })
        })?;
        exchange
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// How one connection to the server ends.
enum Attempt {
    /// What the server sent, which is not empty.
    Received(Vec<u8>),
    NoServer,
    /// A server is there, or was a moment ago, and gave nothing.
    Lost(io::Error),
}

/// The exchange of [`converse`], with a second try when the first is lost.
async fn exchange(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut attempt = attempt(path).await?;
    if matches!(attempt, Attempt::Lost(_)) {
        tokio::time::sleep(RECONNECT_PAUSE).await;
        attempt = self::attempt(path).await?;
    }
    match attempt {
        Attempt::Received(received) => Ok(Some(received)),
        Attempt::NoServer => Ok(None),
        Attempt::Lost(error) => Err(error),
    }
}

/// Connects, sends the status request and reads what comes back, up to the
/// first newline, the end of the stream or one byte more than the longest
/// reply.
async fn attempt(path: &Path) -> io::Result<Attempt> {
    let mut stream = loop {
        match UnixStream::connect(path).await {
            Ok(stream) => break stream,
            // Linux says this of a full queue, where a blocking connect would
            // wait for as long as the server does not accept.
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                tokio::time::sleep(CONNECT_RETRY).await;
            }
            // macOS refuses a full queue as it does a socket that nothing
            // listens on. The lock tells the two apart.
            Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
                return Ok(if claimed(path)? {
                    Attempt::Lost(io::Error::new(
                        ErrorKind::ConnectionRefused,
                        "a server holds the lock but refuses connections",
                    ))
                } else {
                    Attempt::NoServer
                });
            }
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidInput
                ) =>
            {
                return Ok(Attempt::NoServer);
            }
            Err(error) if hung_up(&error) => return Ok(Attempt::Lost(closed(error.kind()))),
            Err(error) => return Err(error),
        }
    };
    let mut received = [0; MAX_REPLY_BYTES + 1];
    let mut length = 0;
    let outcome: io::Result<()> = async {
        stream.write_all(&[STATUS_REQUEST, b"\n"].concat()).await?;
        while length < received.len() && !received[..length].contains(&b'\n') {
            match stream.read(&mut received[length..]).await? {
                0 => break,
                count => length += count,
            }
        }
        Ok(())
    }
    .await;
    match outcome {
        Ok(()) if length == 0 => Ok(Attempt::Lost(closed(ErrorKind::UnexpectedEof))),
        Ok(()) => Ok(Attempt::Received(received[..length].to_vec())),
        Err(error) if length == 0 && hung_up(&error) => Ok(Attempt::Lost(closed(error.kind()))),
        Err(error) => Err(error),
    }
}

/// Whether `error` says that the other end closed the connection.
fn hung_up(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::BrokenPipe
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::NotConnected
    )
}

fn closed(kind: ErrorKind) -> io::Error {
    io::Error::new(kind, "the server closed the connection without answering")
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
    with_suffix(&belay_core::follow_links(db), ".sock")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}
