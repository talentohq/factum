//! The `factum` binary. Everything lives in the library (`lib.rs`), which the window uses too.

fn main() {
    // Make `factum … | head` end quietly, like any Unix command, instead of failing with
    // "Broken pipe" when writing to a pipe that has already closed.
    // SAFETY: the default signal handler is restored before any other threads exist.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    std::process::exit(factum_cli::run());
}
