use std::ffi::OsStr;
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::Command;

const OPEN_REMOTE: &str = "(function()
  local target = vim.json.decode(_A)
  vim.api.nvim_cmd({
    cmd = vim.bo.modified and 'tabedit' or 'edit',
    args = { target.path },
    magic = { file = false, bar = false },
  }, {})
  if target.line > 0 then
    local last = vim.api.nvim_buf_line_count(0)
    vim.api.nvim_win_set_cursor(0, { math.min(target.line, last), 0 })
  end
  return 1
end)()";

/// Build a vi-compatible launch or a one-shot request to an explicitly selected
/// Neovim instance. The caller supplies an absolute path; it need not exist yet.
pub(crate) fn command(
    editor: &OsStr,
    server: Option<&OsStr>,
    filename: &Path,
    line: Option<NonZeroUsize>,
) -> io::Result<Command> {
    let invalid = |message| io::Error::new(io::ErrorKind::InvalidInput, message);
    let invalid_arg = |arg: &OsStr| arg.is_empty() || arg.as_encoded_bytes().contains(&0);
    if invalid_arg(editor) {
        return Err(invalid("editor must be nonempty and contain no NUL"));
    }
    #[cfg(windows)]
    if Path::new(editor).extension().is_some_and(|extension| {
        !extension.eq_ignore_ascii_case("exe") && !extension.eq_ignore_ascii_case("com")
    }) {
        return Err(invalid("editor must be a native Windows executable"));
    }
    if !filename.is_absolute() || invalid_arg(filename.as_os_str()) {
        return Err(invalid("filename must be absolute and contain no NUL"));
    }

    if let Some(server) = server {
        if invalid_arg(server) {
            return Err(invalid("server must be nonempty and contain no NUL"));
        }
        let path = filename
            .to_str()
            .ok_or_else(|| invalid("remote filename must be Unicode"))?;
        let payload = serde_json::json!({
            "path": path,
            "line": line.map_or(0, NonZeroUsize::get),
        });
        // Vimscript single-quoted strings preserve backslashes and escape a
        // quote by doubling it, so JSON reaches Lua as data in luaeval's _A.
        let lua = OPEN_REMOTE.replace('\'', "''");
        let payload = payload.to_string().replace('\'', "''");
        let mut launch = Command::new(editor);
        launch
            .arg("--headless")
            .arg("--server")
            .arg(server)
            .arg("--remote-expr")
            .arg(format!("luaeval('{lua}', '{payload}')"));
        return Ok(launch);
    }

    let mut launch = Command::new(editor);
    if let Some(line) = line {
        launch.arg(format!("+{line}"));
    }
    launch.arg("--").arg(filename);
    Ok(launch)
}

#[cfg(test)]
mod tests {
    use super::command;
    use std::ffi::{OsStr, OsString};
    use std::io::ErrorKind;
    use std::num::NonZeroUsize;
    use std::path::Path;

    #[test]
    fn local_editor_and_path_are_literal_arguments() {
        let filename = std::env::temp_dir().join("+new 'note'; $HOME &.md");
        let editor = OsStr::new("custom vim; --flag");
        let launch = command(editor, None, &filename, NonZeroUsize::new(42)).unwrap();
        assert_eq!(launch.get_program(), editor);
        assert_eq!(
            launch.get_args().collect::<Vec<_>>(),
            ["+42".as_ref(), "--".as_ref(), filename.as_os_str()]
        );
        let launch = command(editor, None, &filename, None).unwrap();
        assert_eq!(
            launch.get_args().collect::<Vec<_>>(),
            ["--".as_ref(), filename.as_os_str()]
        );
    }

    #[test]
    fn rejects_invalid_arguments_before_launch() {
        let filename = std::env::temp_dir().join("note.md");
        let editor = OsStr::new("vi");
        for result in [
            command(OsStr::new(""), None, &filename, None),
            command(OsStr::new("vi\0m"), None, &filename, None),
            command(editor, None, Path::new("relative.md"), None),
            command(editor, None, &filename.with_file_name("a\0b.md"), None),
            command(editor, Some(OsStr::new("")), &filename, None),
            command(editor, Some(OsStr::new("a\0b")), &filename, None),
        ] {
            assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidInput);
        }
        #[cfg(windows)]
        assert_eq!(
            command(OsStr::new("editor.CmD"), None, &filename, None)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidInput
        );
    }

    #[test]
    fn remote_argv_targets_only_the_selected_server() {
        let filename = std::env::temp_dir().join("L'été.md");
        let server = OsStr::new("server name; no shell");
        let launch = command(OsStr::new("custom nvim"), Some(server), &filename, None).unwrap();
        assert_eq!(launch.get_program(), "custom nvim");
        let args: Vec<_> = launch.get_args().collect();
        assert_eq!(args.len(), 5);
        assert_eq!(args[0], "--headless");
        assert_eq!(args[1], "--server");
        assert_eq!(args[2], server);
        assert_eq!(args[3], "--remote-expr");
        assert!(args[4].to_str().unwrap().starts_with("luaeval("));
    }

    #[cfg(unix)]
    #[test]
    fn only_the_path_embedded_in_the_expression_requires_unicode() {
        use std::os::unix::ffi::OsStrExt;

        let raw = OsStr::from_bytes(b"note-\xff.md");
        let filename = std::env::temp_dir().join(raw);
        let local = command(raw, None, &filename, None).unwrap();
        assert_eq!(local.get_program(), raw);
        assert_eq!(local.get_args().last(), Some(filename.as_os_str()));
        let valid_filename = std::env::temp_dir().join("note.md");
        let remote = command(raw, Some(raw), &valid_filename, None).unwrap();
        assert_eq!(remote.get_args().nth(2), Some(raw));
        assert_eq!(
            command(raw, Some(raw), &filename, None).unwrap_err().kind(),
            ErrorKind::InvalidInput,
        );
    }

    #[test]
    #[ignore = "requires Neovim on PATH; run with --ignored"]
    fn remote_opens_literal_filenames_and_keeps_unsaved_edits() {
        use serde_json::{json, Value};
        use std::fs;
        use std::path::PathBuf;
        use std::process::{Child, Command, Stdio};
        use std::thread;
        use std::time::{Duration, Instant};

        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        struct Server(Child);
        impl Drop for Server {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let directory = std::env::temp_dir().join(format!("ig-ed-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let fixture = Fixture(directory);
        #[cfg(windows)]
        let address = OsString::from(format!(r"\\.\pipe\ig-ed-{}", std::process::id()));
        #[cfg(not(windows))]
        let address: OsString = fixture.0.join("s").into_os_string();
        let mut server = Server(
            Command::new("nvim")
                .args(["--headless", "--clean", "-u", "NONE", "-i", "NONE", "-n"])
                .arg("--listen")
                .arg(&address)
                .arg("+lua vim.fn.writefile({}, 'ready')")
                .current_dir(&fixture.0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !fixture.0.join("ready").is_file() {
            assert!(server.0.try_wait().unwrap().is_none(), "Neovim exited");
            assert!(Instant::now() < deadline, "Neovim didn't start listening");
            thread::sleep(Duration::from_millis(10));
        }
        let query = |expression: &str| {
            let output = Command::new("nvim")
                .arg("--headless")
                .arg("--server")
                .arg(&address)
                .args(["--remote-expr", expression])
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        let open = |filename: &Path, line| {
            let output = command(OsStr::new("nvim"), Some(&address), filename, line)
                .unwrap()
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stdout, b"1", "{output:?}");
        };
        let location = || {
            serde_json::from_str::<(PathBuf, usize, usize)>(&query(
                "json_encode([expand('%:p'), line('.'), tabpagenr('$')])",
            ))
            .unwrap()
        };

        #[cfg(windows)]
        let name = "Été # % [x] ' ! $HOME &;.md";
        #[cfg(not(windows))]
        let name = "Été # % [x] ' | echo \" $HOME `=1+2` &; * \\ \n.md";
        let filename = fixture.0.join(name);
        fs::write(&filename, "intro\n\n## Heading\ntext\n").unwrap();
        open(&filename, NonZeroUsize::new(3));
        assert_eq!(location(), (filename.clone(), 3, 1));
        assert_eq!(query("getline('.')"), "## Heading");

        query("execute('set nohidden autowriteall') .. setline(1, 'edited but unsaved')");
        let proposed = fixture.0.join("proposed 'note'.md");
        open(&proposed, NonZeroUsize::new(usize::MAX));
        assert_eq!(location(), (proposed.clone(), 1, 2));
        let original = query("execute('tabprevious') .. json_encode([&modified, getline(1)])");
        assert_eq!(
            serde_json::from_str::<Value>(&original).unwrap(),
            json!([1, "edited but unsaved"])
        );
        assert_eq!(
            fs::read_to_string(&filename).unwrap(),
            "intro\n\n## Heading\ntext\n"
        );
        assert!(!proposed.exists());
    }
}
