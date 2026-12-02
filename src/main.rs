//! Binary entry point for `mantis`.
//!
//! Handles the command-line surface using clap (positional path argument,
//! `--language`, `--completions`, `--print-man-page`, `--update`,
//! `--help`/`--version`), then sets up the terminal: enables raw mode, enters the
//! alternate screen, and turns on mouse capture. It loads the config, constructs
//! the [`App`], installs the filesystem watcher, and runs the synchronous
//! render/poll/dispatch loop in `run_event_loop` until the app asks to quit. On
//! exit it restores the terminal to its original state and prints any deferred
//! config-load warning. This is the only module that uses `anyhow` freely
//! alongside `App::new`; everything below degrades errors into UI messages
//! instead of bubbling them up to here.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::CommandFactory;
use clap::Parser;
use crossterm::{
    event::{EnableMouseCapture, Event},
    execute,
    terminal::{enable_raw_mode, EnterAlternateScreen},
};
use ratatui::{backend::Backend, backend::CrosstermBackend, Terminal};

use mantis::app::App;
use mantis::session::WorkspaceState;
use mantis::workspace::Tabs;
use mantis::{config, event_source, pager, ui};

// ---------------------------------------------------------------------------
// CLI definition
// ---------------------------------------------------------------------------

/// A fast terminal file tree viewer with syntax highlighting, fuzzy search,
/// and mouse support.
#[derive(Parser)]
#[command(
    name = "mantis",
    version,
    about,
    long_about = "A fast terminal file tree viewer — navigate filesystems, preview \
                  files with syntax highlighting, fuzzy-search files and content, \
                  browse git history, and switch themes.\n\
                  \n\
                  Pager mode: with no <PATH> and stdin not a terminal, mantis reads \
                  stdin instead of a directory — diff-shaped input renders as a \
                  navigable side-by-side diff, anything else is syntax-highlighted:\n  \
                  git diff | mantis\n  \
                  kubectl logs pod | mantis",
    max_term_width = 80
)]
struct Cli {
    /// File(s) or directory(ies) to open, each as its own tab (default: current directory)
    #[arg(value_name = "PATH")]
    paths: Vec<PathBuf>,

    /// Force the syntax highlighting language for piped stdin
    #[arg(long = "language", short = 'l', value_name = "LANG")]
    language: Option<String>,

    /// Generate shell completions (bash, zsh, fish, powershell)
    #[arg(long = "completions", value_name = "SHELL")]
    completions: Option<String>,

    /// Print the man page to stdout
    #[arg(long = "print-man-page")]
    print_man_page: bool,

    /// Self-update to the latest release
    #[arg(long = "update")]
    update: bool,
}

/// Prints shell completions for the given shell to stdout.
fn print_completions(shell: &str) -> anyhow::Result<()> {
    let shell = match shell {
        "bash" => clap_complete::Shell::Bash,
        "zsh" => clap_complete::Shell::Zsh,
        "fish" => clap_complete::Shell::Fish,
        "powershell" => clap_complete::Shell::PowerShell,
        other => anyhow::bail!("unsupported shell: {other} (use bash, zsh, fish, or powershell)"),
    };
    let mut cmd = Cli::command();
    let name = cmd.get_name().to_string();
    clap_complete::generate(shell, &mut cmd, name, &mut std::io::stdout());
    Ok(())
}

/// Prints the man page to stdout.
fn print_man_page() -> anyhow::Result<()> {
    let cmd = Cli::command();
    let mut stdout = std::io::stdout();
    let man = clap_mangen::Man::new(cmd);
    man.render(&mut stdout)?;
    Ok(())
}

/// Parses a canonicalized path argument into (root_dir, optional_file_to_open).
fn resolve_root_and_file(arg: &Path) -> (PathBuf, Option<PathBuf>) {
    if arg.is_file() {
        let parent = arg
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        (parent, Some(arg.to_path_buf()))
    } else {
        (arg.to_path_buf(), None)
    }
}

/// Resolves the optional path argument to a canonical path: flag-like args are
/// ignored and a missing arg defaults to the current directory.
fn resolve_input_path(arg: Option<PathBuf>) -> anyhow::Result<PathBuf> {
    let path = arg
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .unwrap_or_else(|| PathBuf::from("."));
    Ok(path.canonicalize()?)
}

/// What `main` should do once arguments are parsed: launch the TUI for one
/// tab per root (optionally revealing `file` in the first), or read piped
/// stdin into a pager view.
enum Startup {
    /// Launch the UI with one tab per entry in `roots`, optionally revealing
    /// `file` in the first tab. `active` indexes the tab that should start
    /// focused (only non-zero when restoring a previous workspace).
    Launch {
        roots: Vec<PathBuf>,
        file: Option<PathBuf>,
        active: usize,
    },
    /// Read stdin into the content pane instead of walking a directory
    /// (`git diff | mantis`). `root` still anchors the (collapsed) tree pane.
    Pager {
        root: PathBuf,
        language: Option<String>,
    },
}

/// Decides what to do with the parsed CLI arguments. Pure and fully
/// testable: the only side-effecting work (terminal setup, reading stdin,
/// the event loop) is deferred to `main` based on the returned `Startup`.
/// `restore` is whatever workspace `main` already loaded (gated on
/// `[tabs] restore_on_launch`) before calling this — kept as a plain
/// parameter rather than read here so this function stays pure.
fn plan_startup(
    paths: Vec<PathBuf>,
    language: Option<String>,
    stdin_piped: bool,
    restore: Option<WorkspaceState>,
) -> anyhow::Result<Startup> {
    // Pager mode triggers when no real path argument was given (missing, or
    // flag-like — the same rule `resolve_input_path` uses to fall back to the
    // current dir) and stdin is a pipe rather than a terminal.
    let has_path_arg = paths
        .first()
        .is_some_and(|a| !a.to_string_lossy().starts_with('-'));
    if stdin_piped && !has_path_arg {
        let root = resolve_input_path(None)?;
        return Ok(Startup::Pager { root, language });
    }
    if !paths.is_empty() {
        let mut roots = Vec::with_capacity(paths.len());
        let mut file = None;
        for (i, path) in paths.into_iter().enumerate() {
            let (root, f) = resolve_root_and_file(&resolve_input_path(Some(path))?);
            if i == 0 {
                file = f;
            }
            roots.push(root);
        }
        return Ok(Startup::Launch {
            roots,
            file,
            active: 0,
        });
    }
    if let Some(ws) = restore {
        return Ok(Startup::Launch {
            roots: ws.roots,
            file: None,
            active: ws.active,
        });
    }
    let (root, file) = resolve_root_and_file(&resolve_input_path(None)?);
    Ok(Startup::Launch {
        roots: vec![root],
        file,
        active: 0,
    })
}

/// A source of input events for the event loop. Abstracted so the loop can be
/// driven by a real terminal in production and a scripted queue in tests.
trait EventSource {
    /// Waits up to `wait` for the next event. Returns `None` on timeout.
    fn next_event(&mut self, wait: Duration) -> anyhow::Result<Option<Event>>;

    /// Returns an already-buffered event without waiting. `None` when none is
    /// immediately available. Never blocks.
    fn try_next_event(&mut self) -> anyhow::Result<Option<Event>>;
}

/// Production event source backed by crossterm's terminal event queue.
struct CrosstermEvents;

impl EventSource for CrosstermEvents {
    fn next_event(&mut self, wait: Duration) -> anyhow::Result<Option<Event>> {
        if crossterm::event::poll(wait)? {
            Ok(Some(crossterm::event::read()?))
        } else {
            Ok(None)
        }
    }

    fn try_next_event(&mut self) -> anyhow::Result<Option<Event>> {
        if crossterm::event::poll(Duration::ZERO)? {
            Ok(Some(crossterm::event::read()?))
        } else {
            Ok(None)
        }
    }
}

#[cfg(unix)]
impl EventSource for event_source::RawEventSource {
    fn next_event(&mut self, wait: Duration) -> anyhow::Result<Option<Event>> {
        self.next_raw_event(wait).map_err(Into::into)
    }

    fn try_next_event(&mut self) -> anyhow::Result<Option<Event>> {
        self.try_next_raw_event().map_err(Into::into)
    }
}

/// On Windows, when stdin is piped (pager mode), redirect the process's
/// standard input handle to `CONIN$` (the console input device) so that
/// crossterm's event system continues to receive keyboard input after the
/// pipe has been drained. Mirrors the Unix `/dev/tty` reopening trick that
/// `less` and other pagers use.
#[cfg(windows)]
// SAFETY: SetStdHandle gets a console handle this process opened and keeps open (it is leaked below).
#[allow(unsafe_code)]
fn redirect_stdin_to_console() -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;

    // Open the console input device. "CONIN$" is the canonical Windows device
    // path for the console input buffer, analogous to `/dev/tty` on Unix.
    let conin = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("CONIN$")
        .map_err(|e| io::Error::new(e.kind(), format!("failed to open CONIN$: {e}")))?;

    let handle = conin.as_raw_handle();

    // Replace the process's stdin handle so that subsequent calls to
    // GetStdHandle(STD_INPUT_HANDLE) — including crossterm's internal ones
    // for event polling — read from the console rather than the drained pipe.
    const STD_INPUT_HANDLE: u32 = 0xFFFFFFF6u32; // (DWORD)-10
    extern "system" {
        fn SetStdHandle(nStdHandle: u32, hHandle: *mut std::ffi::c_void) -> i32;
    }

    unsafe {
        if SetStdHandle(STD_INPUT_HANDLE, handle) == 0 {
            return Err(io::Error::last_os_error());
        }
    }

    // Leak the File handle to keep CONIN$ open for the process lifetime.
    // SetStdHandle does not take ownership, so without this the handle would
    // be closed when `conin` drops, leaving STD_INPUT_HANDLE dangling.
    std::mem::forget(conin);
    Ok(())
}

/// Replaces stdin with the controlling terminal before crossterm configures
/// raw mode. Pager mode consumes the original stdin pipe before the TUI starts,
/// so Unix raw-mode setup would otherwise fail while the event source is
/// correctly prepared to read from `/dev/tty`.
#[cfg(unix)]
fn redirect_stdin_to_tty() -> io::Result<()> {
    redirect_stdin_to_tty_with(|| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")
    })
}

/// Redirects stdin using an injected terminal opener so failure handling can
/// be tested without changing the test process's standard input.
// SAFETY: process-level descriptor and signal setup on descriptors this process owns.
#[allow(unsafe_code)]
#[cfg(unix)]
fn redirect_stdin_to_tty_with(open: impl FnOnce() -> io::Result<std::fs::File>) -> io::Result<()> {
    use std::os::unix::io::AsRawFd;

    let tty =
        open().map_err(|e| io::Error::new(e.kind(), format!("failed to open /dev/tty: {e}")))?;
    let result = unsafe { libc::dup2(tty.as_raw_fd(), libc::STDIN_FILENO) };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if let Some(shell) = &cli.completions {
        return print_completions(shell);
    }
    if cli.print_man_page {
        return print_man_page();
    }
    if cli.update {
        return mantis::update::run_self_update();
    }

    let stdin_piped = pager::is_piped_stdin();
    let restore = if cli.paths.is_empty() && !stdin_piped {
        load_restorable_workspace()
    } else {
        None
    };
    match plan_startup(cli.paths, cli.language, stdin_piped, restore)? {
        Startup::Launch {
            roots,
            file,
            active,
        } => {
            let initial = file.map_or(InitialContent::None, InitialContent::File);
            launch_tui(roots, active, initial)
        }
        Startup::Pager { root, language } => {
            // Read stdin to EOF before touching the terminal, mirroring how
            // `less`/`git`'s built-in pager behave.
            let bytes = pager::read_stdin_bytes()?;
            let parsed = pager::parse_pager_bytes(&bytes);
            launch_tui(vec![root], 0, InitialContent::Pager { parsed, language })
        }
    }
}

/// Loads the persisted workspace manifest, gated on the `[tabs]
/// restore_on_launch` setting of whatever config would apply to the current
/// directory (the only sensible config to consult before any tab root is
/// known). Returns `None` when restore is disabled, no manifest exists, or
/// every root it named is now gone.
fn load_restorable_workspace() -> Option<WorkspaceState> {
    let cwd = std::env::current_dir().ok()?;
    let (cfg, _, _) = config::load(&cwd);
    if !cfg.tabs.restore_on_launch {
        return None;
    }
    mantis::session::load_workspace()
}

/// What the content pane should show right after startup: nothing (default),
/// a revealed path argument, or parsed piped-stdin content (pager mode).
enum InitialContent {
    None,
    File(PathBuf),
    Pager {
        parsed: pager::PagerContent,
        language: Option<String>,
    },
}

/// Puts the terminal into raw/alternate-screen mode, optionally enables the
/// kitty keyboard protocol, runs the app to completion, then restores the
/// terminal regardless of how the app exited. This is the only part of startup
/// that touches the real terminal, so it is not unit-tested.
/// Restores the terminal on drop so that any early `?` return during setup
/// (after raw mode is already enabled) still leaves the terminal usable.
/// Redundant with the explicit restore on the success path, but harmless
/// since `restore_terminal` is idempotent.
struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        mantis::app::restore_terminal();
    }
}

fn launch_tui(roots: Vec<PathBuf>, active: usize, initial: InitialContent) -> anyhow::Result<()> {
    // Whenever stdin isn't the terminal (piped/redirected, e.g. `mantis <
    // /dev/null` or `echo x | mantis some/path`), fd 0 can't supply keyboard
    // events, regardless of whether pager mode is showing piped content or a
    // path argument was also given. Checked once up front, before stdin is
    // read to EOF for pager mode — `isatty` reflects the fd itself, not its
    // read position, so this stays accurate either way.
    let stdin_not_tty = pager::is_piped_stdin();

    // On Windows, when stdin is piped, reopen CONIN$ so that crossterm's
    // event system reads from the console input buffer (not the consumed
    // pipe). Must happen before enable_raw_mode so console modes are set on
    // the new handle. Falls back to the (degraded) default keyboard input
    // if CONIN$ can't be opened, mirroring the Unix `for_tty` fallback
    // rather than aborting startup over it.
    #[cfg(windows)]
    if stdin_not_tty {
        let _ = redirect_stdin_to_console();
    }

    #[cfg(unix)]
    if stdin_not_tty {
        redirect_stdin_to_tty()?;
    }

    install_termination_handlers();
    enable_raw_mode()?;
    mantis::theme::detect_terminal_background();
    // Probe Kitty graphics support before the alternate screen is entered, same
    // as the background query above; the terminal replies land on stdin.
    mantis::graphics::detect::detect();
    let guard = TerminalGuard;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    mantis::app::set_alternate_scroll(false);

    // Enable kitty keyboard protocol on terminals that support it.
    let keyboard_enhanced = event_source::push_keyboard_enhancement_flags().unwrap_or(false);

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.hide_cursor()?;

    // Install panic hook right after terminal setup so that any panic (including
    // abort in release builds) restores the terminal to a usable state.
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if terminal_gone() {
            detach_from_terminal();
        }
        mantis::app::restore_terminal();
        prev(info);
    }));

    // Use a trait-object event source so we can swap between the kitty-aware
    // raw parser (on Unix) and the regular crossterm source. crossterm's own
    // event source already reopens `/dev/tty` when stdin isn't a terminal, so
    // only the custom raw parser needs the explicit fd override.
    #[cfg(unix)]
    let mut events: Box<dyn EventSource> = if keyboard_enhanced {
        if stdin_not_tty {
            Box::new(event_source::RawEventSource::for_tty())
        } else {
            Box::new(event_source::RawEventSource::new())
        }
    } else {
        Box::new(CrosstermEvents)
    };
    #[cfg(not(unix))]
    let mut events: Box<dyn EventSource> = Box::new(CrosstermEvents);

    #[cfg(not(unix))]
    let _ = keyboard_enhanced;

    let result = run_app(&mut terminal, roots, active, initial, events.as_mut());
    if terminal_gone() {
        // Dropping `terminal` below writes to the terminal and, when that
        // fails, prints to stderr; on a closed terminal that print panics and
        // the release build wedged at 100% CPU instead of exiting.
        detach_from_terminal();
    }
    let notes = result?;
    if !notes.is_empty() && !terminal_gone() {
        // Normal screen, so the text stays; `writeln!` can't panic on a closed stderr.
        mantis::app::restore_terminal();
        let mut stderr = io::stderr();
        for note in notes {
            let _ = writeln!(stderr, "{note}");
        }
        std::mem::forget(guard); // a second restore would move the cursor over the text
    }
    Ok(())
}

/// A ratatui backend whose errors `anyhow` can carry (ratatui 0.30 gives each
/// backend its own error type).
trait AppBackend: Backend<Error: std::error::Error + Send + Sync + 'static> {}
impl<B: Backend<Error: std::error::Error + Send + Sync + 'static>> AppBackend for B {}

/// Builds one `App` per entry in `roots`, applies `initial` (a revealed file,
/// piped stdin content, or nothing) to the first tab, runs the event loop
/// against `terminal`, and returns what to tell the user about their config
/// once the loop exits. The caller prints it after restoring the terminal:
/// text written here would land on the alternate screen and vanish with it.
/// Generic over the backend so tests can drive it with `TestBackend`.
fn run_app(
    terminal: &mut Terminal<impl AppBackend>,
    roots: Vec<PathBuf>,
    active: usize,
    initial: InitialContent,
    events: &mut dyn EventSource,
) -> anyhow::Result<Vec<String>> {
    let mut apps = Vec::with_capacity(roots.len());
    let active = active.min(roots.len().saturating_sub(1));
    for (i, root) in roots.into_iter().enumerate() {
        let (cfg, cfg_path, cfg_error) = config::load(&root);
        if i != active {
            // Other tabs load when first shown (`Tabs::ensure_active_loaded`),
            // so only the active one is on the path to the first frame.
            apps.push(App::new_deferred(root, cfg, cfg_path, cfg_error));
            continue;
        }
        let mut app = App::new(root, cfg, cfg_path, cfg_error)?;
        // Drive tree/git refreshes from filesystem events rather than a blind timer.
        app.watch_root();
        app.install_config_watcher();
        apps.push(app);
    }

    let mut tabs = Tabs::new(apps, active);

    // Show the first-run welcome overlay (once ever) on the starting tab.
    if !mantis::session::is_welcome_shown() {
        tabs.active_app_mut().overlays.show_welcome = true;
    }

    match initial {
        InitialContent::File(file) => {
            // A CLI file argument is an explicit user selection and must win
            // over the file restored by the per-root session.
            let app = tabs.active_app_mut();
            app.current_file = None;
            app.open_and_reveal(&file);
        }
        InitialContent::Pager { parsed, language } => {
            tabs.active_app_mut().open_pager_content(parsed, language)
        }
        InitialContent::None => {}
    }

    let loop_result = run_event_loop(terminal, &mut tabs, events);

    // Persist every tab's session and the workspace manifest.
    tabs.save_all_and_persist_workspace();

    loop_result?;

    let mut notes = Vec::new();
    if let Some(err) = &tabs.active_app().config_error {
        notes.push(format!("mantis: ignoring invalid config: {err}"));
    }
    notes.extend(mantis::config::notices::exit_report(
        tabs.apps
            .iter()
            .map(|app| (app.config_path(), app.config.notices.as_slice())),
    ));
    Ok(notes)
}

/// Drives the event loop: renders the UI, pulls the next event from `events`,
/// dispatches it to the app, and calls `tick()` every frame.
///
/// When multiple events are buffered (e.g. a mouse-wheel burst), they are all
/// drained before the next render so the burst collapses into a single frame.
fn run_event_loop(
    terminal: &mut Terminal<impl AppBackend>,
    tabs: &mut Tabs,
    events: &mut dyn EventSource,
) -> anyhow::Result<()> {
    // Right after input we wake every ~16 ms (~60 fps) and redraw each frame so
    // scrolling stays smooth. Once the UI has been quiet for `ACTIVE_WINDOW` we
    // sleep in the input wait for a whole idle frame and redraw only when
    // `tick()` reports a change (a background result, a timer, a fading
    // scrollbar), plus a heartbeat frame as a safety net.
    let mut last_input = std::time::Instant::now();
    let mut last_render: Option<std::time::Instant> = None;
    let mut dirty = true;
    loop {
        let now = std::time::Instant::now();
        let active = now.duration_since(last_input) < ACTIVE_WINDOW;
        if should_render(dirty, active, last_render, now) {
            with_synchronized_update(|| render_frame(terminal, tabs))?;
            last_render = Some(std::time::Instant::now());
            dirty = false;
        }

        let wait = if active {
            ACTIVE_FRAME
        } else {
            App::IDLE_FRAME
        };
        if let Some(event) = events.next_event(wait)? {
            last_input = std::time::Instant::now();
            dirty = true;
            dispatch_event(tabs, event);
            // Drain a burst (e.g. mouse-wheel) so it applies in one frame.
            let mut drained = 0;
            while let Some(event) = events.try_next_event()? {
                dispatch_event(tabs, event);
                drained += 1;
                if drained >= 256 {
                    break; // safety cap: never starve the render
                }
            }
        }

        if tabs.active_app().should_quit || terminal_gone() {
            break;
        }

        tabs.ensure_active_loaded();
        dirty |= tabs.active_app_mut().tick();
        tabs.tick_background();
    }
    Ok(())
}

/// How long after the last input every frame is redrawn (~60 fps).
const ACTIVE_WINDOW: Duration = Duration::from_millis(500);
/// Input wait while active.
const ACTIVE_FRAME: Duration = Duration::from_millis(16);
/// Longest an idle screen goes without a redraw, as a safety net for state
/// that changes without `tick()` reporting it.
const IDLE_HEARTBEAT: Duration = Duration::from_secs(1);

/// Whether the event loop should draw a frame now: always for the first frame,
/// after input or a reported change, every frame while active, and at least
/// once per `IDLE_HEARTBEAT`.
fn should_render(
    dirty: bool,
    active: bool,
    last_render: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    dirty || active || last_render.is_none_or(|t| now.duration_since(t) >= IDLE_HEARTBEAT)
}

/// Set by the SIGHUP/SIGTERM handler installed in `install_termination_handlers`.
#[cfg(unix)]
static TERMINATION_REQUESTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_termination_signal(_sig: libc::c_int) {
    TERMINATION_REQUESTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Makes SIGHUP/SIGTERM end the event loop instead of killing the process
/// mid-frame (which would skip terminal restore). Best-effort.
///
/// A watchdog thread ends the process if it is still alive
/// `TERMINATION_GRACE` after the signal: on a hung-up terminal crossterm's
/// input reader can loop forever on EOF (for example in the startup keyboard
/// query), and the event loop never gets to check the flag.
// SAFETY: process-level descriptor and signal setup on descriptors this process owns.
#[allow(unsafe_code)]
#[cfg(unix)]
fn install_termination_handlers() {
    let handler = on_termination_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGHUP, handler);
        libc::signal(libc::SIGTERM, handler);
    }
    std::thread::spawn(|| {
        termination_watchdog(
            &TERMINATION_REQUESTED,
            Duration::from_millis(100),
            TERMINATION_GRACE,
            || unsafe { libc::_exit(129) },
        )
    });
}

/// How long a clean shutdown may take after SIGHUP/SIGTERM before the
/// watchdog ends the process.
#[cfg(unix)]
const TERMINATION_GRACE: Duration = Duration::from_secs(2);

/// Waits until `requested` is set, gives the normal shutdown `grace` to finish,
/// then calls `exit`. Returns only if `exit` does (tests).
#[cfg_attr(not(unix), allow(dead_code))]
fn termination_watchdog(
    requested: &std::sync::atomic::AtomicBool,
    check_every: Duration,
    grace: Duration,
    exit: impl FnOnce(),
) {
    while !requested.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(check_every);
    }
    std::thread::sleep(grace);
    exit();
}

#[cfg(not(unix))]
fn install_termination_handlers() {}

/// True when the terminal has been closed under us: a termination signal was
/// received, or stdin is a tty whose peer hung up. Without this check the
/// event loop busy-reads EOF forever after the terminal window disappears.
// SAFETY: process-level descriptor and signal setup on descriptors this process owns.
#[allow(unsafe_code)]
#[cfg(unix)]
fn terminal_gone() -> bool {
    if TERMINATION_REQUESTED.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    unsafe {
        if libc::isatty(libc::STDIN_FILENO) != 1 {
            return false;
        }
        let mut pfd = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: 0,
            revents: 0,
        };
        libc::poll(&mut pfd, 1, 0) > 0
            && pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
    }
}

#[cfg(not(unix))]
fn terminal_gone() -> bool {
    false
}

/// Points stdin, stdout and stderr at `/dev/null` once the terminal is gone, so
/// teardown writes (ratatui's `Drop`, `restore_terminal`, the panic hook) cannot
/// fail and the process exits instead of panicking while it shuts down.
#[cfg(unix)]
fn detach_from_terminal() {
    let _ = detach_fds(&[libc::STDIN_FILENO, libc::STDOUT_FILENO, libc::STDERR_FILENO]);
}

#[cfg(not(unix))]
fn detach_from_terminal() {}

/// Replaces each of `fds` with a descriptor for `/dev/null`.
// SAFETY: process-level descriptor and signal setup on descriptors this process owns.
#[allow(unsafe_code)]
#[cfg(unix)]
fn detach_fds(fds: &[libc::c_int]) -> io::Result<()> {
    use std::os::unix::io::AsRawFd;

    let null = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/null")?;
    for &fd in fds {
        if unsafe { libc::dup2(null.as_raw_fd(), fd) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Runs `draw` between terminal "synchronized update" markers (CSI ?2026), so a
/// terminal that supports them presents the whole frame atomically instead of
/// tearing mid-repaint during large redraws. Unsupporting terminals ignore the
/// markers. Skipped when stdout is not a terminal (tests, pipes).
fn with_synchronized_update<T>(draw: impl FnOnce() -> T) -> T {
    use std::io::IsTerminal;
    if !io::stdout().is_terminal() {
        return draw();
    }
    let _ = crossterm::execute!(io::stdout(), crossterm::terminal::BeginSynchronizedUpdate);
    let result = draw();
    let _ = crossterm::execute!(io::stdout(), crossterm::terminal::EndSynchronizedUpdate);
    result
}

/// Clears the terminal when requested, then renders one frame of the UI.
fn render_frame(terminal: &mut Terminal<impl AppBackend>, tabs: &mut Tabs) -> anyhow::Result<()> {
    if tabs.active_app().needs_clear {
        terminal.clear()?;
        terminal.hide_cursor()?;
        tabs.active_app_mut().needs_clear = false;
        // A full clear wipes any inline image too; drop our record of it so the
        // overlay re-transmits on the next frame instead of only re-placing.
        mantis::graphics::clear_all(&mut io::stdout());
    }
    terminal.draw(|f| ui::draw_workspace(f, tabs))?;
    // Inline images are written straight to the terminal on top of the region
    // the content pane reserved for them, after ratatui has painted the frame.
    mantis::graphics::render_overlay(tabs.active_app_mut(), &mut io::stdout());
    Ok(())
}

/// Dispatches a single terminal event to the active tab, handling workspace-list
/// clicks and tab-lifecycle actions along the way (see `Tabs::dispatch_event`).
fn dispatch_event(tabs: &mut Tabs, event: Event) {
    tabs.dispatch_event(event);
}

#[cfg(test)]
#[path = "main_test.rs"]
mod tests;

#[cfg(test)]
#[path = "main_draw_test.rs"]
mod draw_tests;
