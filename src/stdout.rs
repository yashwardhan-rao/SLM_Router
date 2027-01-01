//! Command output. `println!` panics when the reader goes away, as in `slm-router stats | head`.

use std::fmt::Display;
use std::io::{ErrorKind, Write};

/// Print one line. A reader that went away is fine; any other failure, such as a full disk, is an
/// error, so a cut-off `report > file` does not pass for a whole one.
pub fn line(text: impl Display) -> Result<(), String> {
    to(&mut std::io::stdout(), text)
}

/// `println!` through [`line`].
#[macro_export]
macro_rules! outln {
    ($($t:tt)*) => { $crate::stdout::line(format_args!($($t)*)) };
}

fn to(out: &mut impl Write, text: impl Display) -> Result<(), String> {
    match writeln!(out, "{text}").and_then(|()| out.flush()) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => Err(format!("cannot write the output: {e}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fails(ErrorKind);
    impl Write for Fails {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn only_a_reader_that_went_away_is_ignored() {
        assert!(to(&mut Fails(ErrorKind::BrokenPipe), "x").is_ok());
        assert!(to(&mut Fails(ErrorKind::StorageFull), "x").is_err());
    }
}
