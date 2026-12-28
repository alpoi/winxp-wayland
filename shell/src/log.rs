//! Messages on stderr, for both programs (winxp-shell and winxp-xembed).

/// Print a message to stderr, after the program's name, if it can be. Not `eprintln!`, which
/// panics when it can't: stderr is the session's terminal, which is hung up (EIO) at the session's
/// end, just when the display going away is to be reported, and a panic in a GLib callback aborts.
macro_rules! log {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stderr(),
            "{}: {}",
            env!("CARGO_BIN_NAME"),
            format_args!($($arg)*)
        );
    }};
}
