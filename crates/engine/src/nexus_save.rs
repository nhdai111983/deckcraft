//! NexusOffice: putting a saved file in the place of the old one, when something else has that
//! open for a moment.

use std::io;
use std::time::Duration;

/// What to add to the refusal `e` of a new file beside the old one: on Windows "access denied" (5)
/// is also what a file open in another program gives, and here it is the folder.
pub(crate) fn refused_by_folder(e: &io::Error) -> &'static str {
    folder_refusal(e, cfg!(windows))
}

fn folder_refusal(e: &io::Error, windows: bool) -> &'static str {
    if windows && e.raw_os_error() == Some(5) { ". This folder doesn't let the app create files in it" } else { "" }
}

/// How often, and after how long, a file that is busy is tried again.
const BUSY_RETRIES: u32 = 4;
const BUSY_WAIT: Duration = Duration::from_millis(120);

/// Runs `rename`, which puts the new file in the place of the old one. A refusal because that is in
/// use for the moment (a virus scanner or a cloud folder reading it) is tried again for about half
/// a second.
pub(crate) fn replace(rename: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    replace_with(rename, |e| is_busy(e, cfg!(windows)), || std::thread::sleep(BUSY_WAIT))
}

fn replace_with(mut rename: impl FnMut() -> io::Result<()>, busy: impl Fn(&io::Error) -> bool, mut wait: impl FnMut()) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match rename() {
            Err(e) if busy(&e) && tries < BUSY_RETRIES => {
                tries += 1;
                wait();
            }
            done => return done,
        }
    }
}

/// Whether `e` may pass by itself: a network share that says the file is busy, or on Windows a
/// sharing or lock violation (32, 33), or the "access denied" (5) a reader that lets others delete
/// the file causes. Elsewhere those numbers mean other things.
fn is_busy(e: &io::Error, windows: bool) -> bool {
    e.kind() == io::ErrorKind::ResourceBusy || (windows && matches!(e.raw_os_error(), Some(5 | 32 | 33)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Only Windows' "access denied" needs telling apart from a file open elsewhere.
    #[test]
    fn a_folder_that_refuses_is_named() {
        let denied = io::Error::from_raw_os_error(5);
        assert!(folder_refusal(&denied, true).contains("folder") && folder_refusal(&denied, false).is_empty());
        assert!(folder_refusal(&io::Error::from_raw_os_error(112), true).is_empty());
    }

    /// A file busy for a moment takes the save; one that stays busy, and any other failure, is
    /// told, the last without waiting.
    #[test]
    fn a_busy_file_is_tried_again_for_a_moment() {
        let save = |refusals: u32, code: i32| {
            let (left, waits) = (Cell::new(refusals), Cell::new(0));
            let rename = || match left.get() {
                0 => Ok(()),
                n => {
                    left.set(n - 1);
                    Err(io::Error::from_raw_os_error(code))
                }
            };
            let done = replace_with(rename, |e| is_busy(e, true), || waits.set(waits.get() + 1));
            (done.map_err(|e| e.raw_os_error()), waits.get())
        };
        for code in [5, 32, 33] {
            assert_eq!(save(2, code), (Ok(()), 2), "{code}");
            assert_eq!(save(u32::MAX, code), (Err(Some(code)), BUSY_RETRIES), "{code}");
        }
        assert_eq!(save(1, 112), (Err(Some(112)), 0), "a full disk stays full");
        assert!(!is_busy(&io::Error::from_raw_os_error(5), false), "5 is another error elsewhere");
    }
}
