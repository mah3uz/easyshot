use std::io::{Write, stdin, stdout};

fn main() -> std::io::Result<()> {
    es_whisper::worker::run(stdin(), stdout())?;
    // Stands in for whisper.cpp, which prints to stdout when it likes.
    stdout().write_all(b"printed by a library\n")
}
