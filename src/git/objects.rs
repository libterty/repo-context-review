//! Reads blobs from one running `git cat-file --batch`.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout};

const MISSING_OBJECT: &str = "Missing Git object. Check snapshot availability.";
const TRUNCATED_OBJECT: &str = "Truncated Git object";

/// What one `cat-file --batch` request returned.
#[derive(Debug, PartialEq, Eq)]
pub enum Object {
    Blob(Vec<u8>),
    /// Bigger than the limit; its content was read past, not kept.
    Oversize,
}

/// One running `git cat-file --batch`. Requests and replies alternate, so nothing is ever left
/// unread in the pipe; dropping the stream closes both pipes and reaps the process.
pub struct ObjectStream {
    pub(super) child: Child,
    pub(super) stdin: Option<ChildStdin>,
    pub(super) stdout: Option<BufReader<ChildStdout>>,
}

impl ObjectStream {
    /// The blob `id`, or `Oversize` when it is bigger than `limit` bytes (the stream then stays
    /// aligned for the next request). Anything that is not a blob is an error.
    pub fn blob(&mut self, id: &str, limit: usize) -> Result<Object, String> {
        let (Some(stdin), Some(stdout)) = (self.stdin.as_mut(), self.stdout.as_mut()) else {
            return Err(TRUNCATED_OBJECT.to_owned());
        };
        stdin
            .write_all(id.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush())
            .map_err(|err| format!("Git failed: {err}"))?;
        let mut header = Vec::new();
        stdout
            .read_until(b'\n', &mut header)
            .map_err(|err| format!("Git failed: {err}"))?;
        let size = parse_blob_header(&header).ok_or(MISSING_OBJECT)?;
        if size > limit as u64 {
            // The content plus the newline git writes after it.
            let skipped = io::copy(
                &mut stdout.by_ref().take(size.saturating_add(1)),
                &mut io::sink(),
            )
            .map_err(|err| format!("Git failed: {err}"))?;
            return if skipped == size.saturating_add(1) {
                Ok(Object::Oversize)
            } else {
                Err(TRUNCATED_OBJECT.to_owned())
            };
        }
        let mut data = vec![0; usize::try_from(size).map_err(|_| TRUNCATED_OBJECT)?];
        stdout
            .read_exact(&mut data)
            .map_err(|_| TRUNCATED_OBJECT.to_owned())?;
        let mut newline = [0u8; 1];
        match stdout.read_exact(&mut newline) {
            Ok(()) if newline == *b"\n" => Ok(Object::Blob(data)),
            _ => Err(TRUNCATED_OBJECT.to_owned()),
        }
    }
}

impl Drop for ObjectStream {
    fn drop(&mut self) {
        // Closing stdin ends git's loop; closing stdout first means a reply nobody reads cannot
        // block it.
        self.stdin.take();
        self.stdout.take();
        let _ = self.child.wait();
    }
}

/// `<id> blob <size>` gives the size; `<id> missing` and other types give `None`.
fn parse_blob_header(header: &[u8]) -> Option<u64> {
    let fields: Vec<&[u8]> = header
        .split(u8::is_ascii_whitespace)
        .filter(|field| !field.is_empty())
        .collect();
    let [_, b"blob", size] = fields.as_slice() else {
        return None;
    };
    std::str::from_utf8(size).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_headers_must_be_three_fields_with_a_blob_type() {
        assert_eq!(parse_blob_header(b"abc blob 12\n"), Some(12));
        assert_eq!(parse_blob_header(b"abc blob 0\n"), Some(0));
        for bad in [
            &b"abc missing\n"[..],
            b"abc tree 12\n",
            b"abc blob\n",
            b"abc blob x\n",
            b"abc blob -1\n",
            b"abc blob 1 2\n",
            b"",
        ] {
            assert_eq!(parse_blob_header(bad), None, "{bad:?}");
        }
    }
}
