use std::{
    error::Error as _,
    fs,
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    os::unix::{
        fs::{FileTypeExt, PermissionsExt, symlink},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use belay_core::{Categorize, Category, Render, Report, ServerReport, Status, Style};
use belay_discovery::{Bound, Claim, Error, ServerStatus, StatusText, query, report};
use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use tokio::runtime::Runtime;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct App {
    url: String,
    port: u16,
}

fn app() -> App {
    App {
        url: "http://127.0.0.1:7".into(),
        port: 7,
    }
}

/// A temporary directory and a database path in it. The name is short because
/// macOS limits a socket path to about 100 bytes.
fn database() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("d.db");
    (dir, db)
}

fn socket(db: &Path) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".sock");
    name.into()
}

/// A server on its own runtime, so that a test can block on the client side.
/// Fields drop in order: the runtime stops answering before `Bound` goes.
struct Server {
    _runtime: Runtime,
    _bound: Bound,
}

fn answer(bound: Bound) -> Server {
    let status = ServerStatus::current("1.2.3", app());
    let answerer = bound.answerer(&status).unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.spawn(answerer.run());
    Server {
        _runtime: runtime,
        _bound: bound,
    }
}

fn serve(db: &Path) -> Server {
    answer(Claim::acquire(db).unwrap().bind().unwrap())
}

/// A peer that is not a belay server: it reads the request of one client and
/// hands the connection to `reply`.
fn peer(db: &Path, reply: impl FnOnce(UnixStream) + Send + 'static) {
    let listener = UnixListener::bind(socket(db)).unwrap();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut request = String::new();
        BufReader::new(&stream).read_line(&mut request).unwrap();
        assert_eq!(request, "status\n");
        reply(stream);
    });
}

fn peer_sending(db: &Path, reply: Vec<u8>) {
    peer(db, move |mut stream| {
        // The client may hang up before it has read everything.
        let _ = stream.write_all(&reply);
    });
}

fn ask(db: &Path) -> Result<Option<ServerStatus<App>>, Error> {
    query(db)
}

#[test]
fn a_round_trip_carries_the_version_and_the_process_id() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let status = ask(&db).unwrap().unwrap();
    assert_eq!(status.version.as_deref(), Some("1.2.3"));
    assert_eq!(status.pid, Some(std::process::id()));
    assert_eq!(status.app, app());
}

#[test]
fn a_second_claim_is_refused_and_names_the_holder() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let error = Claim::acquire(&db).unwrap_err();
    assert_eq!(error.category(), Category::Failure);
    assert_eq!(
        error.to_string(),
        format!("a server is already serving {}", db.display())
    );
    let Error::AlreadyServing { holder, .. } = error else {
        panic!("{error:?}");
    };
    let holder = holder.unwrap();
    assert_eq!(holder.pid, Some(std::process::id()));
    assert_eq!(holder.app["url"], app().url.as_str());
    // The refusal did not disturb the first server.
    assert!(ask(&db).unwrap().is_some());
}

#[test]
fn a_holder_that_does_not_answer_yet_is_unknown() {
    let (_dir, db) = database();
    let _bound = Claim::acquire(&db).unwrap().bind().unwrap();
    let start = Instant::now();
    let error = Claim::acquire(&db).unwrap_err();
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_millis(1900), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    assert!(
        matches!(error, Error::AlreadyServing { holder: None, .. }),
        "{error:?}"
    );
}

#[test]
fn clients_that_connect_before_run_are_answered() {
    let (_dir, db) = database();
    let bound = Claim::acquire(&db).unwrap().bind().unwrap();
    let mut early = UnixStream::connect(socket(&db)).unwrap();
    early.write_all(b"status\n").unwrap();
    let _server = answer(bound);
    let mut reply = String::new();
    early.read_to_string(&mut reply).unwrap();
    assert!(reply.contains("\"version\":\"1.2.3\""), "{reply}");
}

#[test]
fn dropping_the_server_removes_the_socket_and_frees_the_claim() {
    let (_dir, db) = database();
    let server = serve(&db);
    assert!(socket(&db).exists());
    drop(server);
    assert!(!socket(&db).exists());
    assert!(ask(&db).unwrap().is_none());
    assert!(db.with_file_name("d.db.sock.lock").exists());
    Claim::acquire(&db).unwrap();
}

#[test]
fn a_stale_socket_means_no_server_and_is_replaced() {
    let (_dir, db) = database();
    drop(UnixListener::bind(socket(&db)).unwrap());
    assert!(socket(&db).exists());
    assert!(ask(&db).unwrap().is_none());
    // A claim that is never bound leaves the socket path alone.
    drop(Claim::acquire(&db).unwrap());
    assert!(socket(&db).exists());
    let _server = serve(&db);
    assert_eq!(ask(&db).unwrap().unwrap().app, app());
}

#[test]
fn another_file_at_the_socket_path_is_left_alone() {
    let (_dir, db) = database();
    fs::write(socket(&db), "keep").unwrap();
    let error = Claim::acquire(&db).unwrap().bind().unwrap_err();
    assert!(matches!(error, Error::Listen { .. }), "{error:?}");
    assert_eq!(error.category(), Category::Storage);
    assert_eq!(fs::read_to_string(socket(&db)).unwrap(), "keep");
    // The failed claim is gone, lock included.
    drop(Claim::acquire(&db).unwrap());
    assert_eq!(fs::read_to_string(socket(&db)).unwrap(), "keep");
}

#[test]
fn the_socket_is_for_this_user_only() {
    let (_dir, db) = database();
    let _bound = Claim::acquire(&db).unwrap().bind().unwrap();
    let found = fs::symlink_metadata(socket(&db)).unwrap();
    assert!(found.file_type().is_socket());
    assert_eq!(found.permissions().mode() & 0o777, 0o600);
}

#[test]
fn an_unknown_request_is_answered_with_an_error() {
    let (_dir, db) = database();
    let _server = serve(&db);
    for request in [&b"nonsense\n"[..], b"\xff\n"] {
        let mut stream = UnixStream::connect(socket(&db)).unwrap();
        stream.write_all(request).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        assert_eq!(reply, "{\"error\":\"unknown request\"}\n");
    }
}

#[test]
fn a_stalled_client_delays_nobody_and_is_dropped() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let start = Instant::now();
    let mut stalled = UnixStream::connect(socket(&db)).unwrap();
    assert!(ask(&db).unwrap().is_some());
    let answered = start.elapsed();
    assert!(answered < Duration::from_secs(1), "{answered:?}");

    stalled
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reply = Vec::new();
    stalled.read_to_end(&mut reply).unwrap();
    let closed = start.elapsed();
    assert!(reply.is_empty(), "{reply:?}");
    assert!(closed >= Duration::from_millis(1900), "{closed:?}");
    assert!(closed < Duration::from_secs(3), "{closed:?}");
}

#[test]
fn an_oversized_request_does_not_stop_the_server() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let mut stream = UnixStream::connect(socket(&db)).unwrap();
    // The server may close before all of it is written.
    let _ = stream.write_all(&[b'x'; 100_000]);
    drop(stream);
    assert!(ask(&db).unwrap().is_some());
}

/// The query must fail as timed out, within 3 seconds.
fn assert_times_out(db: &Path) {
    let start = Instant::now();
    let error = ask(db).unwrap_err();
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    assert_eq!(error.category(), Category::Storage);
    let Error::Query { source, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(source.kind(), ErrorKind::TimedOut);
}

#[test]
fn a_peer_that_never_replies_times_out() {
    let (_dir, db) = database();
    peer(&db, |_stream| thread::sleep(Duration::from_secs(10)));
    assert_times_out(&db);
}

#[test]
fn a_peer_that_trickles_bytes_times_out() {
    let (_dir, db) = database();
    peer(&db, |mut stream| {
        while stream.write_all(b" ").is_ok() {
            thread::sleep(Duration::from_millis(200));
        }
    });
    assert_times_out(&db);
}

/// A valid status whose JSON is `length` bytes long.
fn status_of_length(length: usize) -> ServerStatus<App> {
    let mut status = ServerStatus {
        version: None,
        pid: None,
        app: App {
            url: String::new(),
            port: 7,
        },
    };
    let empty = serde_json::to_string(&status).unwrap().len();
    status.app.url = "u".repeat(length - empty);
    status
}

fn line_of_length(length: usize) -> Vec<u8> {
    let mut line = serde_json::to_vec(&status_of_length(length)).unwrap();
    assert_eq!(line.len(), length);
    line.push(b'\n');
    line
}

#[test]
fn an_oversized_reply_is_refused() {
    let (_dir, db) = database();
    peer_sending(&db, line_of_length(4097));
    let error = ask(&db).unwrap_err();
    assert_eq!(error.category(), Category::Storage);
    let Error::Reply { reason, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(reason, "longer than 4096 bytes");
}

#[test]
fn the_longest_reply_is_sent_and_read() {
    let (_dir, db) = database();
    let bound = Claim::acquire(&db).unwrap().bind().unwrap();
    let error = bound.answerer(&status_of_length(4097)).unwrap_err();
    assert!(matches!(error, Error::Reply { .. }), "{error:?}");

    let answerer = bound.answerer(&status_of_length(4096)).unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.spawn(answerer.run());
    assert_eq!(ask(&db).unwrap().unwrap().app, status_of_length(4096).app);
}

/// The query must fail because the server hung up, and say so.
fn assert_closed_without_answering(db: &Path) {
    let error = ask(db).unwrap_err();
    assert_eq!(error.category(), Category::Storage);
    let Error::Query { source, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(
        source.to_string(),
        "the server closed the connection without answering"
    );
}

#[test]
fn a_server_that_keeps_hanging_up_is_an_error() {
    let (_dir, db) = database();
    let listener = UnixListener::bind(socket(&db)).unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream.unwrap());
        }
    });
    assert_closed_without_answering(&db);
}

#[test]
fn a_query_cut_off_by_a_stopping_server_finds_no_server() {
    let (_dir, db) = database();
    let listener = UnixListener::bind(socket(&db)).unwrap();
    let path = socket(&db);
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        // In the order a server stops: the socket goes, then the connection.
        fs::remove_file(path).unwrap();
        drop(listener);
        drop(stream);
    });
    assert!(ask(&db).unwrap().is_none());
}

#[test]
fn a_query_cut_off_once_is_asked_again() {
    let (_dir, db) = database();
    let listener = UnixListener::bind(socket(&db)).unwrap();
    thread::spawn(move || {
        drop(listener.accept().unwrap());
        let (stream, _) = listener.accept().unwrap();
        BufReader::new(&stream)
            .read_line(&mut String::new())
            .unwrap();
        (&stream)
            .write_all(b"{\"port\":7,\"url\":\"u\"}\n")
            .unwrap();
    });
    assert_eq!(ask(&db).unwrap().unwrap().app.url, "u");
}

/// Clients that meet a server starting or stopping get an answer, "no server"
/// or an error that says what happened.
#[test]
fn queries_during_starts_and_stops_fail_only_in_known_ways() {
    let (_dir, db) = database();
    let stopped = AtomicBool::new(false);
    thread::scope(|scope| {
        let clients: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut unexpected = Vec::new();
                    while !stopped.load(Ordering::Relaxed) {
                        match ask(&db) {
                            Ok(_) => {}
                            Err(Error::Query { source, .. })
                                if source.to_string().starts_with("the server closed")
                                    || source.to_string().starts_with("a server holds") => {}
                            Err(error) => unexpected.push(format!("{error:?}")),
                        }
                    }
                    unexpected
                })
            })
            .collect();
        for _ in 0..300 {
            drop(serve(&db));
        }
        stopped.store(true, Ordering::Relaxed);
        for client in clients {
            let unexpected = client.join().unwrap();
            assert!(
                unexpected.is_empty(),
                "{}: {:?}",
                unexpected.len(),
                &unexpected[..unexpected.len().min(5)]
            );
        }
    });
}

#[test]
fn a_reply_from_an_older_server_has_no_version_or_process_id() {
    let (_dir, db) = database();
    peer_sending(
        &db,
        b"{\"port\":7,\"url\":\"http://127.0.0.1:7\"}\n".to_vec(),
    );
    let status = ask(&db).unwrap().unwrap();
    assert_eq!(status.version, None);
    assert_eq!(status.pid, None);
    assert_eq!(status.app, app());
}

#[test]
fn an_older_client_reads_a_new_reply() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let mut stream = UnixStream::connect(socket(&db)).unwrap();
    stream.write_all(b"status\n").unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    assert!(line.contains("\"pid\":"), "{line}");
    assert_eq!(serde_json::from_str::<App>(&line).unwrap(), app());
}

#[test]
fn absent_fields_are_left_out_of_the_reply() {
    let status = ServerStatus {
        version: None,
        pid: None,
        app: app(),
    };
    assert_eq!(
        serde_json::to_string(&status).unwrap(),
        "{\"url\":\"http://127.0.0.1:7\",\"port\":7}"
    );
}

fn describe(db: &Path) -> ServerReport {
    report(db, |app: &App| app.url.clone())
}

#[test]
fn the_report_says_that_no_server_is_running() {
    let (_dir, db) = database();
    assert!(matches!(describe(&db), ServerReport::NotRunning));
}

#[test]
fn the_report_describes_a_running_server() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let ServerReport::Running {
        address,
        version,
        pid,
    } = describe(&db)
    else {
        panic!("not running");
    };
    assert_eq!(address, app().url);
    assert_eq!(version.as_deref(), Some("1.2.3"));
    assert_eq!(pid, Some(std::process::id()));
}

#[test]
fn the_report_gives_the_problem_and_its_cause() {
    let (_dir, db) = database();
    peer(&db, |_stream| thread::sleep(Duration::from_secs(10)));
    let ServerReport::Unreachable { problem } = describe(&db) else {
        panic!("reachable");
    };
    let cause = std::io::Error::from(ErrorKind::TimedOut).to_string();
    assert_eq!(
        problem,
        format!(
            "cannot ask the server at {}: {cause}",
            socket(&db).display()
        )
    );
}

#[test]
fn a_missing_database_directory_cannot_be_locked() {
    let (dir, _) = database();
    let db = dir.path().join("missing/d.db");
    let error = Claim::acquire(&db).unwrap_err();
    assert_eq!(error.category(), Category::Storage);
    assert!(error.source().is_some());
    let Error::Lock { path, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(path, dir.path().join("missing/d.db.sock.lock"));
}

#[test]
fn a_socket_path_too_long_to_bind_has_no_server() {
    let (dir, _) = database();
    let db = dir.path().join("d".repeat(200));
    assert!(ask(&db).unwrap().is_none());
    let error = Claim::acquire(&db).unwrap().bind().unwrap_err();
    assert!(matches!(error, Error::Listen { .. }), "{error:?}");
}

#[test]
fn the_answering_future_can_move_between_threads() {
    fn send<T: Send>(_: &T) {}
    let (_dir, db) = database();
    let bound = Claim::acquire(&db).unwrap().bind().unwrap();
    let status = ServerStatus::current("1.2.3", app());
    send(&bound.answerer(&status).unwrap().run());
}

impl StatusText for App {
    fn text(&self) -> String {
        self.url.clone()
    }
}

#[test]
fn a_server_status_renders_as_a_command_result() {
    let status = ServerStatus::current("1.2.3", app());
    let pid = std::process::id();
    assert_eq!(
        status.json().unwrap(),
        format!(r#"{{"version":"1.2.3","pid":{pid},"url":"http://127.0.0.1:7","port":7}}"#)
    );
    assert_eq!(status.text(&Style { color: false }), "http://127.0.0.1:7");
    assert_eq!(status.raw(), None);
    assert_eq!(Report::status(&status), Status::Done);
    assert!(status.warnings().is_empty());
}

#[test]
fn a_link_to_the_database_shares_its_server() {
    let (dir, db) = database();
    let link = dir.path().join("l.db");
    symlink(&db, &link).unwrap();

    // The database need not exist yet, on either side.
    let server = serve(&link);
    assert!(socket(&db).exists());
    assert!(!socket(&link).exists());
    for path in [&db, &link] {
        assert!(ask(path).unwrap().is_some(), "{}", path.display());
        let error = Claim::acquire(path).unwrap_err();
        assert!(matches!(error, Error::AlreadyServing { .. }), "{error:?}");
    }
    drop(server);

    let _server = serve(&db);
    assert!(ask(&link).unwrap().is_some());
    let error = Claim::acquire(&link).unwrap_err();
    assert!(matches!(error, Error::AlreadyServing { .. }), "{error:?}");
}

/// Connects clients that hang up at once until the listener of `db` takes no
/// more, as polling a suspended server does.
fn fill_backlog(db: &Path) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    // A non-blocking connect: a blocking one would wait here forever on Linux.
    let full = runtime.block_on(async {
        for _ in 0..100_000 {
            if tokio::net::UnixStream::connect(socket(db)).await.is_err() {
                return true;
            }
        }
        false
    });
    assert!(full, "the backlog did not fill");
}

#[test]
fn a_server_with_a_full_backlog_is_unreachable_not_absent() {
    let (_dir, db) = database();
    let _bound = Claim::acquire(&db).unwrap().bind().unwrap();
    fill_backlog(&db);

    let start = Instant::now();
    let error = ask(&db).unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(matches!(error, Error::Query { .. }), "{error:?}");

    let start = Instant::now();
    let error = Claim::acquire(&db).unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(
        matches!(error, Error::AlreadyServing { holder: None, .. }),
        "{error:?}"
    );
}

#[test]
fn a_query_in_progress_does_not_refuse_a_claim() {
    let (_dir, db) = database();
    drop(Claim::acquire(&db).unwrap());
    // What a query holds for an instant to learn whether a server is there.
    let probe = fs::File::open(db.with_file_name("d.db.sock.lock")).unwrap();
    probe.lock_shared().unwrap();
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        drop(probe);
    });
    Claim::acquire(&db).unwrap();
    release.join().unwrap();
}

#[test]
fn a_query_works_inside_a_runtime() {
    let (_dir, db) = database();
    let _server = serve(&db);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    assert!(runtime.block_on(async { ask(&db) }).unwrap().is_some());
}
