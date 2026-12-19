//! Kitty direct PNG transfers. File names never enter the terminal protocol.
use igneous_core::{preview, workspace::Workspace};
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::Path,
};

pub(super) fn editor_image(args: &[OsString]) -> Option<Value> {
    let [root, path, row] = args else { return None };
    let root = Path::new(root);
    if !root.is_absolute() {
        return None;
    }
    let ws = Workspace::configured(root, Some(root)).ok()?;
    let (source, bytes) = preview::image_at(&ws, path.to_str()?, row.to_str()?.parse().ok()?)?;
    Some(json!({"version":1,"source":source,"png":encode(&bytes)}))
}

fn encode(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = u32::from_be_bytes([
            0,
            chunk[0],
            chunk.get(1).copied().unwrap_or_default(),
            chunk.get(2).copied().unwrap_or_default(),
        ]);
        for i in 0..4 {
            out.push(if i > chunk.len() {
                '='
            } else {
                LETTERS[((word >> (18 - 6 * i)) & 63) as usize] as char
            });
        }
    }
    out
}

#[derive(Clone, Copy)]
pub(super) struct Kitty {
    tmux: bool,
    id: u32,
}

impl Kitty {
    pub fn detect() -> Option<Self> {
        let tmux = std::env::var_os("TMUX").is_some();
        let enabled = if tmux {
            std::env::var("IGNEOUS_KITTY_TMUX").as_deref() == Ok("1")
        } else {
            std::env::var("TERM").as_deref() == Ok("xterm-kitty")
        };
        enabled.then_some(Self {
            tmux,
            id: 0x8000_0000 | std::process::id(),
        })
    }

    fn command(self, out: &mut impl Write, body: &str) -> io::Result<()> {
        if self.tmux {
            write!(out, "\x1bPtmux;\x1b\x1b_G{body}\x1b\x1b\\\x1b\\")
        } else {
            write!(out, "\x1b_G{body}\x1b\\")
        }
    }

    pub fn clear(self, out: &mut impl Write) -> io::Result<()> {
        self.command(out, &format!("a=d,d=I,i={},q=2;", self.id))
    }

    pub fn paint(self, out: &mut impl Write, bytes: &[u8], cols: u16, rows: u16) -> io::Result<()> {
        let data = encode(bytes);
        let mut prefix = format!("a=T,f=100,C=1,q=2,i={},c={cols},r={rows},", self.id);
        for start in (0..data.len()).step_by(4096) {
            let end = (start + 4096).min(data.len());
            let more = u8::from(end < data.len());
            self.command(out, &format!("{prefix}m={more};{}", &data[start..end]))?;
            prefix.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_chunks_and_padding() {
        assert_eq!(encode(b"a"), "YQ==");
        assert_eq!(encode(b"ab"), "YWI=");
        assert_eq!(encode(b"abc"), "YWJj");
        for tmux in [false, true] {
            let kitty = Kitty { tmux, id: 123 };
            let mut out = Vec::new();
            kitty.paint(&mut out, &vec![0; 3073], 18, 6).unwrap();
            kitty.clear(&mut out).unwrap();
            let wire = String::from_utf8(out).unwrap();
            assert_eq!(wire.matches("m=1;").count(), 1);
            assert!(wire.contains("m=0;AA=="));
            assert!(wire.contains("a=d,d=I,i=123"));
            assert_eq!(wire.matches("Ptmux;").count(), if tmux { 3 } else { 0 });
        }
    }
}
