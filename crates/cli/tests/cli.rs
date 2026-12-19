use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "igneous cli {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_igneous"))
            .current_dir(&self.0)
            .env_remove("IGNEOUS_CONFIG")
            .args(args)
            .output()
            .unwrap()
    }

    fn configured_cli(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_igneous"));
        command
            .current_dir(&self.0)
            .env("IGNEOUS_CONFIG", self.0.join("templates.yaml"))
            .args(args);
        command
    }

    fn machine(&self, status: i32, args: &[&str]) -> Value {
        let mut argv = vec!["--json"];
        argv.extend_from_slice(args);
        let output = self.cli(&argv);
        assert_eq!(output.status.code(), Some(status), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        assert_eq!(output.stdout.last(), Some(&b'\n'));
        assert_eq!(
            output.stdout.iter().filter(|&&byte| byte == b'\n').count(),
            1
        );
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["schema_version"], 1);
        assert_eq!(response["ok"], status == 0);
        response[if status == 0 { "data" } else { "error" }].clone()
    }
}

const TEMPLATE_CONFIG: &str = "workspace: notes\nexclude: [drafts]\ntemplates:\n  meeting: |\n    ---\n    tags: [meeting]\n    ---\n    # Séance {{title}}\n    $(touch EXECUTED) ${HOME}\n  empty: ''\n";
const TEMPLATE_SOURCE: &str =
    "---\ntags: [meeting]\n---\n# Séance {{title}}\n$(touch EXECUTED) ${HOME}\n";

#[test]
fn research_template_creates_a_valid_stub_and_preserves_existing_notes() {
    const SKILL: &str = include_str!("../../../.opencode/skills/knowledge-management/SKILL.md");
    let configuration = skill_block(SKILL, "### Paper-note template", "```yaml")
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("papers")).unwrap();
    let config = fixture.0.join("templates.yaml");
    fs::write(&config, &configuration).unwrap();
    let path = "papers/Study notes.md";
    let run = || {
        fixture
            .configured_cli(&["--json", "new", "paper", path])
            .output()
            .unwrap()
    };
    let output = run();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({"schema_version":1,"ok":true,"data":{"path":path}})
    );
    assert_eq!(
        fixture.machine(0, &["inspect", path])["metadata"],
        json!({"tags":["research/papers"]})
    );
    assert_eq!(
        fixture.machine(0, &["validate", path])["diagnostics"],
        json!([])
    );
    let note = fixture.0.join(path);
    let mut source = fs::read_to_string(&note).unwrap();
    for heading in [
        "Summary",
        "Evidence",
        "Limitations",
        "Open questions",
        "Sources",
    ] {
        let line = format!("## {heading}");
        assert!(source.lines().any(|actual| actual == line));
    }
    source.push_str("\nHuman review notes.\n");
    fs::write(&note, &source).unwrap();

    let output = run();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["error"]["code"],
        "io"
    );
    assert_eq!(fs::read_to_string(note).unwrap(), source);
    assert_eq!(fs::read_to_string(config).unwrap(), configuration);
}

#[test]
fn templates_create_only_on_request_and_keep_literal_markdown() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.0.join("notes/team")).unwrap();
    fs::create_dir(fixture.0.join("alternate")).unwrap();
    let config = fixture.0.join("templates.yaml");
    fs::write(&config, TEMPLATE_CONFIG).unwrap();
    let call = |args: &[&str]| fixture.configured_cli(args).output().unwrap();
    assert!(call(&["list"]).status.success());
    assert!(call(&["new", "--help"]).status.success());
    assert_eq!(
        fs::read_dir(fixture.0.join("notes/team")).unwrap().count(),
        0
    );
    fs::write(fixture.0.join("notes/invalid-utf8.md"), [0xff]).unwrap();

    let args = ["--json", "new", "meeting", "team/Séance 1.MD"];
    let output = call(&args);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({"schema_version":1,"ok":true,"data":{"path":"team/Séance 1.MD"}})
    );
    let note = fixture.0.join("notes/team/Séance 1.MD");
    assert_eq!(fs::read(&note).unwrap(), TEMPLATE_SOURCE.as_bytes());
    fs::write(&note, "externally edited").unwrap();
    let conflict = call(&args);
    assert_eq!(conflict.status.code(), Some(3));
    assert_eq!(fs::read_to_string(&note).unwrap(), "externally edited");
    assert_eq!(
        fs::read_dir(fixture.0.join("notes/team")).unwrap().count(),
        1
    );
    assert!(!fixture.0.join("EXECUTED").exists());
    assert_eq!(fs::read_to_string(config).unwrap(), TEMPLATE_CONFIG);

    let output = call(&[
        "--workspace",
        "alternate",
        "new",
        "empty",
        "--",
        "-empty.md",
    ]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"-empty.md\n");
    assert_eq!(
        fs::read(fixture.0.join("alternate/-empty.md")).unwrap(),
        b""
    );
}

#[test]
fn templates_refuse_bad_requests_without_writing() {
    let fixture = Fixture::new();
    for path in ["notes/.igneous", "notes/.git", "notes/drafts"] {
        fs::create_dir_all(fixture.0.join(path)).unwrap();
    }
    let config = fixture.0.join("templates.yaml");
    fs::write(&config, TEMPLATE_CONFIG).unwrap();
    let absolute = fixture.0.join("outside.md");
    for (args, status, code) in [
        (&["new"][..], 2, "usage"),
        (&["new", "meeting"], 2, "usage"),
        (&["new", "unknown", "note.md"], 2, "usage"),
        (&["new", "meeting", "../outside.md"], 2, "usage"),
        (&["new", "meeting", absolute.to_str().unwrap()], 2, "usage"),
        (&["new", "meeting", r"C:\outside.md"], 2, "usage"),
        (&["new", "meeting", "a.md:extra.md"], 2, "usage"),
        (&["new", "meeting", "NUL.md"], 2, "usage"),
        (&["new", "meeting", "wrong.txt"], 2, "usage"),
        (&["new", "meeting", "absent/note.md"], 3, "io"),
        (&["new", "meeting", ".git/note.md"], 2, "usage"),
        (&["new", "meeting", ".igneous/note.md"], 2, "usage"),
        (&["new", "meeting", "drafts/note.md"], 2, "usage"),
    ] {
        let output = fixture
            .configured_cli(&["--json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(status), "{args:?}: {output:?}");
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["error"]["code"], code);
    }
    assert_eq!(
        fixture.machine(2, &["new", "meeting", "note.md"])["code"],
        "usage"
    );
    fs::write(&config, "workspace: notes\ntemplates: {meeting: [a, b]}\n").unwrap();
    let output = fixture
        .configured_cli(&["--json", "new", "meeting", "note.md"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("template"));
    for path in ["notes/.igneous", "notes/.git", "notes/drafts"] {
        assert_eq!(fs::read_dir(fixture.0.join(path)).unwrap().count(), 0);
    }
    assert_eq!(fs::read_dir(fixture.0.join("notes")).unwrap().count(), 3);
    assert!(!absolute.exists());
}

#[test]
fn templates_refuse_excluded_directory_and_file_aliases() {
    let fixture = Fixture::new();
    let notes = fixture.0.join("notes");
    fs::create_dir_all(notes.join("drafts")).unwrap();
    fs::create_dir_all(notes.join("Team/private")).unwrap();
    fs::create_dir_all(notes.join("Café")).unwrap();
    fs::write(
        fixture.0.join("templates.yaml"),
        "workspace: notes\nexclude: [drafts, team/private, Café, blocked.md, Café.md]\ntemplates: {meeting: body}\n",
    )
    .unwrap();
    for path in [
        "DRAFTS/note.md",
        "Team/private/note.md",
        "BLOCKED.MD",
        "Cafe\u{301}.md",
        "Cafe\u{301}/note.md",
    ] {
        let output = fixture
            .configured_cli(&["--json", "new", "meeting", path])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{path}: {output:?}");
        assert!(!notes.join(path).exists());
    }

    let result = fixture
        .configured_cli(&["new", "meeting", "Team/allowed.md"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert_eq!(fs::read(notes.join("Team/allowed.md")).unwrap(), b"body");
}

#[test]
fn templates_have_one_winner_when_creating_the_same_note() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("notes")).unwrap();
    fs::write(
        fixture.0.join("templates.yaml"),
        "workspace: notes\ntemplates: {first: body one, second: body two}\n",
    )
    .unwrap();
    let first = fixture
        .configured_cli(&["new", "first", "note.md"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let second = fixture
        .configured_cli(&["new", "second", "note.md"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let statuses = [first, second].map(|mut child| child.wait().unwrap().code());
    let expected = match statuses {
        [Some(0), Some(3)] => "body one",
        [Some(3), Some(0)] => "body two",
        _ => panic!("expected exactly one creation: {statuses:?}"),
    };
    assert_eq!(
        fs::read_to_string(fixture.0.join("notes/note.md")).unwrap(),
        expected
    );
    assert_eq!(fs::read_dir(fixture.0.join("notes")).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn templates_report_write_failure_without_unlinking_or_replacing_the_note() {
    let fixture = Fixture::new();
    let notes = fixture.0.join("notes");
    fs::create_dir(&notes).unwrap();
    let template = "x".repeat(4096);
    let config = fixture.0.join("templates.yaml");
    fs::write(
        &config,
        format!("workspace: notes\ntemplates: {{large: {template}}}\n"),
    )
    .unwrap();
    let output = Command::new("sh")
        .current_dir(&fixture.0)
        .env("IGNEOUS_CONFIG", config)
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 1 || exit 99; exec \"$@\"",
            "file-size-limited",
            env!("CARGO_BIN_EXE_igneous"),
            "--json",
            "new",
            "large",
            "note.md",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    let message = serde_json::from_slice::<Value>(&output.stdout).unwrap();
    assert_eq!(message["error"]["code"], "io");
    let note = notes.join("note.md");
    let partial = fs::read(&note).unwrap();
    assert!(!partial.is_empty() && partial.len() < template.len());
    assert!(template.as_bytes().starts_with(&partial));
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 1);

    let retry = fixture
        .configured_cli(&["new", "large", "note.md"])
        .output()
        .unwrap();
    assert_eq!(retry.status.code(), Some(3), "{retry:?}");
    assert_eq!(fs::read(note).unwrap(), partial);
}

#[cfg(unix)]
#[test]
fn templates_refuse_parent_and_destination_symlinks() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let notes = fixture.0.join("notes");
    fs::create_dir(&notes).unwrap();
    let outside = fixture.0.join("outside");
    fs::create_dir(&outside).unwrap();
    let original = outside.join("unchanged.md");
    fs::write(&original, "original").unwrap();
    symlink(&original, notes.join("existing.md")).unwrap();
    symlink(outside.join("missing.md"), notes.join("dangling.md")).unwrap();
    symlink(&outside, notes.join("escape")).unwrap();
    fs::write(fixture.0.join("templates.yaml"), TEMPLATE_CONFIG).unwrap();
    for path in ["existing.md", "dangling.md", "escape/new.md"] {
        let output = fixture
            .configured_cli(&["new", "meeting", path])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(3), "{path}: {output:?}");
    }
    assert_eq!(fs::read_to_string(&original).unwrap(), "original");
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    assert_eq!(fs::read_dir(&notes).unwrap().count(), 3);
    assert!(fs::symlink_metadata(notes.join("dangling.md"))
        .unwrap()
        .is_symlink());
}

#[test]
fn same_relative_note_stays_isolated_between_cli_workspaces() {
    let fixture = Fixture::new();
    for (root, title, tag) in [("alpha", "First", "one"), ("beta", "Second", "two")] {
        fs::create_dir(fixture.0.join(root)).unwrap();
        fs::write(
            fixture.0.join(root).join("same.md"),
            format!("---\ntitle: {title}\ntags: [{tag}]\n---\n"),
        )
        .unwrap();
    }
    for (root, title, tag) in [
        ("alpha", "First", "one"),
        ("beta", "Second", "two"),
        ("alpha", "First", "one"),
    ] {
        let data = fixture.machine(0, &["--workspace", root, "list"]);
        assert_eq!(
            data["documents"],
            json!([{"path":"same.md","title":title,"tags":[tag]}])
        );
    }
}

#[test]
fn shared_config_selects_root_and_applies_literal_exclusions() {
    let fixture = Fixture::new();
    for dir in [
        ".igneous",
        "configured",
        "configured/draft notes",
        "explicit",
    ] {
        fs::create_dir(fixture.0.join(dir)).unwrap();
    }
    fs::write(fixture.0.join("vault.md"), "# Vault").unwrap();
    fs::write(fixture.0.join("configured/only.md"), "# Configured").unwrap();
    fs::write(
        fixture.0.join("configured/draft notes/skip.md"),
        "# Excluded",
    )
    .unwrap();
    fs::write(fixture.0.join("explicit/override.md"), "# Explicit").unwrap();
    let config = fixture.0.join("shared config.yaml");
    let original = "workspace: configured\nexclude: [draft notes]\nunknown: {preserved: true}\n";
    fs::write(&config, original).unwrap();

    let call = |status, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_igneous"))
            .current_dir(&fixture.0)
            .env("IGNEOUS_CONFIG", &config)
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(status), "{output:?}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    assert_eq!(
        call(0, &["list"])["data"]["documents"],
        json!([
            {"path":"only.md","title":"only","tags":[]}
        ])
    );
    assert_eq!(
        call(0, &["--workspace", "explicit", "list"])["data"]["documents"],
        json!([{"path":"override.md","title":"override","tags":[]}])
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    fs::write(&config, "exclude: [../outside]\n").unwrap();
    let error = call(3, &["list"]);
    assert!(error["error"]["message"]
        .as_str()
        .unwrap()
        .contains("exclude"));
    fs::write(&config, "workspace: [not, a, root]\n").unwrap();
    assert_eq!(call(3, &["list"])["error"]["code"], "io");
    fs::write(&config, "workspace: first\nworkspace: second\n").unwrap();
    assert_eq!(call(3, &["list"])["error"]["code"], "io");
    fs::write(&config, vec![b' '; 64 * 1024 + 1]).unwrap();
    assert!(call(3, &["list"])["error"]["message"]
        .as_str()
        .unwrap()
        .contains("64 KiB"));
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn metadata_filters_combine_with_labels_and_text_search() {
    let fixture = Fixture::new();
    let expected = "---\ntitle: Wind Lab\nyear: 2024\nstatus: to review\nauthors: [Ada Lovelace, René Dubois]\ntags: [paper]\n---\nWind data\n";
    fs::write(fixture.0.join("paper.md"), expected).unwrap();
    for (path, year, status, authors, tags) in [
        (
            "wrong-year.md",
            "2023",
            "to review",
            "[Ada Lovelace, René Dubois]",
            "[paper]",
        ),
        (
            "string-year.md",
            "'2024'",
            "to review",
            "[Ada Lovelace, René Dubois]",
            "[paper]",
        ),
        (
            "wrong-status.md",
            "2024",
            "To Review",
            "[Ada Lovelace, René Dubois]",
            "[paper]",
        ),
        (
            "one-author.md",
            "2024",
            "to review",
            "[Ada Lovelace]",
            "[paper]",
        ),
        (
            "bad-authors.md",
            "2024",
            "to review",
            "[Ada Lovelace, René Dubois, 7]",
            "[paper]",
        ),
        (
            "wrong-tag.md",
            "2024",
            "to review",
            "[Ada Lovelace, René Dubois]",
            "[draft]",
        ),
    ] {
        fs::write(
            fixture.0.join(path),
            format!("---\ntitle: Wind Lab\nyear: {year}\nstatus: {status}\nauthors: {authors}\ntags: {tags}\n---\nWind data\n"),
        )
        .unwrap();
    }
    fs::write(fixture.0.join("missing.md"), "Wind data\n").unwrap();
    let filters = [
        "--year",
        "2024",
        "--status",
        "to review",
        "--author",
        "Ada Lovelace",
        "--author",
        "René Dubois",
        "--tag-all",
        "paper",
    ];
    for mut args in [vec!["list"], vec!["search", "wind"]] {
        args.extend(filters);
        assert_eq!(
            fixture.machine(0, &args),
            json!({"documents":[{"path":"paper.md","title":"Wind Lab","tags":["paper"]}]})
        );
    }
    let mut args = vec!["grep", "Wind data"];
    args.extend(filters);
    assert_eq!(
        fixture.machine(0, &args),
        json!({"matches":[{"path":"paper.md","line":8,"text":"Wind data"}]})
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("paper.md")).unwrap(),
        expected
    );
}

#[test]
fn research_status_preserves_custom_and_absent_values() {
    const SKILL: &str = include_str!("../../../.opencode/skills/knowledge-management/SKILL.md");
    let example = skill_block(SKILL, "### Reading and review status", "```markdown")
        .collect::<Vec<_>>()
        .join("\r\n");
    let fixture = Fixture::new();
    let notes = [
        ("review.md", example.as_str()),
        ("absent.md", "---\nreview: {queue: local}\n---\n"),
        ("generic.md", "---\nstatus: {build: passing}\n---\n"),
    ];
    for (path, source) in notes {
        fs::write(fixture.0.join(path), source).unwrap();
    }

    let inspected = fixture.machine(0, &["inspect", "review.md"]);
    assert_eq!(inspected["metadata"]["status"], "à relire");
    assert_eq!(inspected["metadata"]["review"], json!({"queue": "local"}));
    assert!(fixture.machine(0, &["inspect", "absent.md"])["metadata"]
        .get("status")
        .is_none());
    assert_eq!(
        fixture.machine(0, &["inspect", "generic.md"])["metadata"]["status"],
        json!({"build": "passing"})
    );
    assert_eq!(fixture.machine(0, &["validate"])["diagnostics"], json!([]));
    assert_eq!(
        fixture.machine(0, &["list", "--status", "à relire"]),
        json!({"documents":[{"path":"review.md","title":"review","tags":[]}]})
    );
    assert_eq!(
        fixture.machine(0, &["list", "--status", "À relire"]),
        json!({"documents":[]})
    );
    for (path, source) in notes {
        assert_eq!(fs::read(fixture.0.join(path)).unwrap(), source.as_bytes());
    }
}

#[test]
fn research_provenance_preserves_complete_partial_and_legacy_records() {
    const SKILL: &str = include_str!("../../../.opencode/skills/knowledge-management/SKILL.md");
    let example = skill_block(SKILL, "## Example research note", "```markdown")
        .collect::<Vec<_>>()
        .join("\n");
    let fixture = Fixture::new();
    let notes = [
        ("paper.md", example.as_str()),
        ("partial.md", "---\ntitle: Partial record\nyear: 1950\n---\n"),
        (
            "legacy.md",
            "---\nauthors: [Alan M. Turing, 12]\nyear: '1950'\ndoi: null\nsource_url: [local]\ncitation: {style: local}\n---\n",
        ),
        ("broken.md", "---\nauthors: [\n---\n"),
    ];
    for (path, source) in notes {
        fs::write(fixture.0.join(path), source).unwrap();
    }

    assert_eq!(
        fixture.machine(0, &["inspect", "paper.md"])["metadata"],
        json!({
            "title": "Computing Machinery and Intelligence",
            "authors": ["Alan M. Turing"],
            "year": 1950,
            "doi": "10.1093/mind/LIX.236.433",
            "source_url": "https://doi.org/10.1093/mind/LIX.236.433",
            "citation": "Turing, A. M. (1950). Computing Machinery and Intelligence. Mind, 59(236), 433–460.",
            "status": "to review",
            "tags": ["research/papers"]
        })
    );
    assert_eq!(
        fixture.machine(0, &["inspect", "partial.md"])["metadata"],
        json!({"title":"Partial record","year":1950})
    );
    assert_eq!(
        fixture.machine(0, &["inspect", "legacy.md"])["metadata"],
        json!({
            "authors":["Alan M. Turing",12],"year":"1950","doi":null,
            "source_url":["local"],"citation":{"style":"local"}
        })
    );
    for path in ["paper.md", "partial.md", "legacy.md"] {
        assert_eq!(
            fixture.machine(0, &["validate", path])["diagnostics"],
            json!([])
        );
    }
    assert_eq!(
        fixture.machine(4, &["validate", "broken.md"])["details"]["diagnostics"][0]["code"],
        "invalid_yaml"
    );
    assert_eq!(
        fixture.machine(0, &["list", "--year", "1950"]),
        json!({"documents":[
            {"path":"paper.md","title":"Computing Machinery and Intelligence","tags":["research/papers"]},
            {"path":"partial.md","title":"Partial record","tags":[]}
        ]})
    );
    assert_eq!(
        fixture.machine(0, &["list", "--author", "Alan M. Turing"]),
        json!({"documents":[
            {"path":"paper.md","title":"Computing Machinery and Intelligence","tags":["research/papers"]}
        ]})
    );
    for (path, source) in notes {
        assert_eq!(fs::read(fixture.0.join(path)).unwrap(), source.as_bytes());
    }
}

#[test]
fn metadata_filters_diagnose_invalid_arguments() {
    let fixture = Fixture::new();
    for (args, expected) in [
        (&["list", "--year", "twenty"][..], "--year"),
        (&["list", "--year", "9223372036854775808"], "--year"),
        (&["list", "--year", "1", "--year", "2"], "only"),
        (&["list", "--status", "unread", "--status", "read"], "only"),
        (&["search", "wind", "--author", ""], "--author"),
        (&["grep", "wind", "--status"], "--status"),
        (&["list", "--status", "--author"], "--status requires"),
        (&["list", "--author", "--year"], "--author requires"),
        (&["list", "--typo"], "list --help"),
        (&["graph", "--year", "2024"], "--year"),
    ] {
        let error = fixture.machine(2, args);
        assert_eq!(error["code"], "usage");
        assert!(
            error["message"].as_str().unwrap().contains(expected),
            "{error}"
        );
    }
}

#[test]
fn full_text_grep_returns_literal_lines_and_observes_changes() {
    let fixture = Fixture::new();
    let original = "---\r\ntags: [paper, systems]\r\n---\r\n# Δ[x]  Δ[x]\r\nδ[x]\r\nliteral Δ[x]";
    let source = fixture.0.join("a note.md");
    fs::write(&source, original).unwrap();
    fs::write(
        fixture.0.join("b.md"),
        "---\ntags: [paper, lab, archived]\n---\nΔ[x]",
    )
    .unwrap();
    fs::write(fixture.0.join("c.md"), "Δ[x]").unwrap();
    assert_eq!(
        fixture.machine(0, &["grep", "Δ[x]"]),
        json!({"matches":[
            {"path":"a note.md","line":4,"text":"# Δ[x]  Δ[x]"},
            {"path":"a note.md","line":6,"text":"literal Δ[x]"},
            {"path":"b.md","line":4,"text":"Δ[x]"},
            {"path":"c.md","line":1,"text":"Δ[x]"}
        ]})
    );
    assert_eq!(
        fixture.machine(0, &["grep", "  "])["matches"],
        json!([{"path":"a note.md","line":4,"text":"# Δ[x]  Δ[x]"}])
    );
    let filtered = fixture.machine(
        0,
        &[
            "grep",
            "Δ[x]",
            "--tag-all",
            "paper",
            "--tag-any",
            "systems",
            "--tag-any",
            "lab",
            "--exclude-tag",
            "archived",
        ],
    );
    assert_eq!(
        filtered["matches"],
        json!([
            {"path":"a note.md","line":4,"text":"# Δ[x]  Δ[x]"},
            {"path":"a note.md","line":6,"text":"literal Δ[x]"}
        ])
    );
    assert_eq!(fs::read_to_string(&source).unwrap(), original);
    fs::write(&source, "after edit\n\n-literal Δ[x]\n").unwrap();
    assert_eq!(
        fixture.machine(0, &["grep", "--", "-literal"])["matches"],
        json!([{"path":"a note.md","line":3,"text":"-literal Δ[x]"}])
    );
    let human = fixture.cli(&["grep", "--", "-literal"]);
    assert!(human.status.success());
    assert_eq!(human.stdout, "a note.md:3:-literal Δ[x]\n".as_bytes());
    assert_eq!(
        fixture.machine(0, &["grep", "missing"])["matches"],
        json!([])
    );
    for args in [&["grep"][..], &["grep", ""], &["grep", "--"]] {
        assert_eq!(fixture.machine(2, args)["code"], "usage");
    }
}

#[test]
fn full_text_grep_reports_source_limits_without_partial_success() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("a.md"), "hit\n").unwrap();
    let problematic = fixture.0.join("b.md");
    fs::write(&problematic, vec![b'x'; 8 * 1024 * 1024 + 1]).unwrap();
    assert_eq!(fixture.machine(3, &["grep", "hit"])["code"], "io");
    fs::write(&problematic, b"hit\n\xff").unwrap();
    assert_eq!(fixture.machine(3, &["grep", "hit"])["code"], "io");
}

#[test]
fn fuzzy_search_ranks_titles_and_paths_and_reuses_label_filters() {
    let fixture = Fixture::new();
    let exact = "---\ntitle: Wind Lab\ntags: [paper, systems]\n---\n# Body";
    for (path, source) in [
        (
            "a.md",
            "---\ntitle: Wind Lab\ntags: [paper, systems, archived]\n---",
        ),
        ("b.md", exact),
        ("z.md", "---\ntitle: Wind Laboratory\ntags: [paper]\n---"),
        (
            "d.md",
            "---\ntitle: An Early Wind Lab\ntags: [systems]\n---",
        ),
        ("e.md", "---\ntitle: Western Indoor Laboratory\n---"),
        ("greek.md", "---\ntitle: Δέλτα Lab\n---"),
        ("wind lab.md", "---\ntitle: Other\ntags: [paper, lab]\n---"),
    ] {
        fs::write(fixture.0.join(path), source).unwrap();
    }
    let result = fixture.machine(0, &["search", "  WIND LAB  "]);
    let rows = result["documents"].as_array().unwrap();
    let paths: Vec<_> = rows
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        ["a.md", "b.md", "z.md", "wind lab.md", "d.md", "e.md"]
    );
    assert_eq!(
        rows[1],
        json!({"path":"b.md","title":"Wind Lab","tags":["paper","systems"]})
    );
    let filtered = fixture.machine(
        0,
        &[
            "search",
            "wind lab",
            "--tag-all",
            "paper",
            "--tag-any",
            "systems",
            "--tag-any",
            "lab",
            "--exclude-tag",
            "archived",
        ],
    );
    let paths: Vec<_> = filtered["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["b.md", "wind lab.md"]);
    assert_eq!(
        fixture.machine(0, &["search", "ΔΈΛΤΑ LAB"])["documents"][0]["path"],
        "greek.md"
    );
    assert_eq!(
        fixture.machine(0, &["search", "zzzz"])["documents"],
        json!([])
    );
    assert_eq!(
        fixture.machine(0, &["search", "--", "-prefix", "--tag-all", "paper"])["documents"],
        json!([])
    );
    for args in [
        &["search"][..],
        &["search", "\u{2003}"],
        &["search", "--"],
        &["search", "--tag-all", "paper"],
    ] {
        assert_eq!(fixture.machine(2, args)["code"], "usage");
    }
    assert_eq!(fs::read_to_string(fixture.0.join("b.md")).unwrap(), exact);
}

#[cfg(unix)]
#[test]
fn fuzzy_search_rejects_non_unicode_queries() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let fixture = Fixture::new();
    let output = Command::new(env!("CARGO_BIN_EXE_igneous"))
        .current_dir(&fixture.0)
        .args(["--json", "search"])
        .arg(OsString::from_vec(vec![0xff]))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["error"]["message"], "QUERY must be Unicode");
}

#[test]
fn related_ranks_notes_and_explains_distinct_evidence() {
    let fixture = Fixture::new();
    for (path, text) in [
        (
            "a note.md",
            "---\ntags: [paper]\n---\n[b](b.md) [again](b.md) [unresolved](missing.md)",
        ),
        ("b.md", "---\ntags: [paper]\n---\n[a](<a note.md>)"),
        ("c.md", "---\ntags: [paper]\n---\n# Shared"),
        ("d.md", "[a](<a note.md>)"),
        ("e.md", "---\ntags: [Paper]\n---\n# Unrelated"),
    ] {
        fs::write(fixture.0.join(path), text).unwrap();
    }
    assert_eq!(
        fixture.machine(0, &["related", "a note.md"]),
        json!({
            "source":"a note.md",
            "related":[
                {"path":"b.md","score":5,"shared_tags":["paper"],"outgoing":true,"incoming":true},
                {"path":"d.md","score":2,"shared_tags":[],"outgoing":false,"incoming":true},
                {"path":"c.md","score":1,"shared_tags":["paper"],"outgoing":false,"incoming":false}
            ]
        })
    );
    assert_eq!(
        fixture.machine(0, &["related", "e.md"])["related"],
        json!([])
    );
    assert_eq!(fixture.machine(3, &["related", "missing.md"])["code"], "io");
    assert_eq!(
        fixture.machine(2, &["related", "../a note.md"])["code"],
        "usage"
    );
}

#[test]
fn metadata_sort_list_preserves_defaults_filters_and_exact_keys() {
    let fixture = Fixture::new();
    for (path, source) in [
        ("a.md", "# No frontmatter"),
        ("b.md", "---\n'Lab.Résultat': null\n---\n"),
        (
            "c.md",
            "---\n'Lab.Résultat': 2\ntags: [paper]\nstatus: read\n---\n",
        ),
        (
            "d.md",
            "---\n'Lab.Résultat': 1\ntags: [paper]\nstatus: read\n---\n",
        ),
        (
            "e.md",
            "---\nLab: {Résultat: 0}\ntags: [paper]\nstatus: read\n---\n",
        ),
        ("f.md", "---\n'lab.résultat': 0\n---\n"),
        (
            "g.md",
            "---\n'Lab.Résultat': 3\ntags: [paper]\nstatus: draft\n---\n",
        ),
        ("h.md", "---\n'--key': yes\n'': true\n' key ': true\n---\n"),
    ] {
        fs::write(fixture.0.join(path), source).unwrap();
    }
    for (args, expected) in [
        (vec![], "abcdefgh"),
        (vec!["--sort-by", "Lab.Résultat"], "dcgabefh"),
        (
            vec![
                "--sort-by",
                "Lab.Résultat",
                "--descending",
                "--tag-all",
                "paper",
                "--status",
                "read",
            ],
            "cde",
        ),
        (vec!["--sort-by=--key"], "habcdefg"),
        (vec!["--sort-by="], "habcdefg"),
        (vec!["--sort-by", " key "], "habcdefg"),
        (vec!["--sort-by", "Unknown", "--descending"], "abcdefgh"),
    ] {
        let mut command = vec!["list"];
        command.extend(args);
        let data = fixture.machine(0, &command);
        let order: String = data["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["path"].as_str().unwrap().chars().next().unwrap())
            .collect();
        assert_eq!(order, expected, "{command:?}");
    }
    assert_eq!(
        fixture.cli(&["list", "--sort-by", "Lab.Résultat"]).stdout,
        b"d.md  d\nc.md  c\ng.md  g\na.md  a\nb.md  b\ne.md  e\nf.md  f\nh.md  h\n"
    );
}

#[test]
fn metadata_sort_rejects_invalid_options_and_keeps_tui_terminal_requirement() {
    let fixture = Fixture::new();
    for args in [
        vec!["list", "--descending"],
        vec!["list", "--sort-by"],
        vec!["list", "--sort-by", "--descending"],
        vec!["list", "--sort-by", "year", "--sort-by=title"],
        vec!["list", "--sort-by", "year", "--descending", "--descending"],
        vec!["graph", "--sort-by", "year"],
        vec!["grep", "paper", "--sort-by", "year"],
        vec!["search", "paper", "--sort-by", "year"],
    ] {
        assert_eq!(fixture.machine(2, &args)["code"], "usage");
    }
    let output = fixture.cli(&["tui", "--sort-by", "year", "--descending"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires a terminal"));
}

#[test]
fn tui_requires_a_terminal_and_rejects_machine_mode() {
    let fixture = Fixture::new();
    let output = fixture.cli(&[
        "--workspace",
        "missing",
        "tui",
        "--no-color",
        "--tag-all",
        "paper",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("requires a terminal"));
    let error = fixture.machine(2, &["tui"]);
    assert_eq!(error["code"], "usage");
    assert!(error["message"]
        .as_str()
        .unwrap()
        .contains("does not support --json"));
    let option = fixture.cli(&["tui", "--unknown"]);
    assert_eq!(option.status.code(), Some(2));
    let configured = fixture.cli(&[
        "tui",
        "--editor",
        "editor with spaces",
        "--nvim-server",
        "test.sock",
    ]);
    assert_eq!(configured.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&configured.stderr).contains("requires a terminal"));
    for flag in ["--editor", "--nvim-server"] {
        let missing = fixture.cli(&["tui", flag]);
        assert_eq!(missing.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&missing.stderr).contains(&format!("{flag} requires")));
    }
}

#[test]
fn inventory_help_and_version_do_not_need_a_workspace() {
    let fixture = Fixture::new();
    assert_eq!(fixture.cli(&[]).status.code(), Some(2));
    assert_eq!(fixture.cli(&["--version"]).stdout, b"igneous 0.1.0\n");
    let help = fixture.cli(&["--help"]);
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for command in [
        "doctor", "refresh", "list", "graph", "tags", "inspect", "validate", "tui", "related",
    ] {
        assert!(help
            .lines()
            .any(|line| line.starts_with(&format!("  {command} "))));
        assert!(fixture.cli(&[command, "--help"]).status.success());
    }
    let graph_help = String::from_utf8(fixture.cli(&["graph", "--help"]).stdout).unwrap();
    for filter in ["--tag-all TAG", "--tag-any TAG", "--exclude-tag TAG"] {
        assert!(graph_help.contains(filter));
    }
    assert_eq!(fixture.machine(2, &["--help"])["code"], "usage");
    assert_eq!(fixture.machine(2, &["search"])["code"], "usage");
    for argv in [
        &["--help", "--json"][..],
        &["--version", "--json"],
        &["--workspace", "--json", "list"],
    ] {
        let output = fixture.cli(argv);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stderr.is_empty());
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["error"]["code"], "usage");
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn rename_requires_review_and_preserves_recoverable_originals() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o700)).unwrap();
    let note = fixture.0.join("old.md");
    let other = fixture.0.join("other.md");
    let dest = fixture.0.join("next.md");
    let source="---\r\ntitle: old.md\r\n---\r\n# Chapter\r\n[go](old.md#chapter) \u{0060}[[old]]\u{0060}\r\n";
    fs::write(&note, source).unwrap();
    fs::write(&other, "[[old]] [go](old.md)").unwrap();
    fs::set_permissions(&note, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
    let args = ["rename", "old.md", "next.md"];
    let run = |apply: bool, during: fn(&std::path::Path)| {
        let mut child = fixture
            .configured_cli(&args)
            .env_remove("IGNEOUS_CONFIG")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut preview = String::new();
        for line in (&mut stdout).lines() {
            let line = line.unwrap();
            if line.starts_with("Type APPLY ") {
                break;
            }
            preview.push_str(&line);
        }
        assert!(
            preview.contains("other.md")
                && preview.contains("old.md#chapter")
                && preview.contains("next.md#chapter"),
            "{preview}"
        );
        during(&fixture.0);
        let answer = if apply {
            format!("APPLY {}", child.id())
        } else {
            "no".to_owned()
        };
        writeln!(child.stdin.take().unwrap(), "{answer}").unwrap();
        child.wait_with_output().unwrap()
    };
    assert!(run(false, |_| {}).status.success());
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 2);
    assert_eq!(
        run(true, |dir| fs::write(dir.join("other.md"), "external")
            .unwrap())
        .status
        .code(),
        Some(3)
    );
    assert_eq!(fs::read_to_string(&other).unwrap(), "external");
    fs::write(&other, "[[old]] [go](old.md)").unwrap();
    assert_eq!(
        run(true, |dir| fs::write(dir.join("next.md"), "collision")
            .unwrap())
        .status
        .code(),
        Some(3)
    );
    assert_eq!(fs::read_to_string(&dest).unwrap(), "collision");
    fs::remove_file(&dest).unwrap();
    let output = run(true, |_| {});
    assert!(output.status.success(), "{output:?}");
    assert!(!note.exists());
    assert_eq!(
        fs::read_to_string(dest).unwrap(),
        source.replace("(old.md#", "(next.md#")
    );
    assert_eq!(fs::read_to_string(other).unwrap(), "[[next]] [go](next.md)");
    let recovery = fs::read_dir(&fixture.0)
        .unwrap()
        .map(|f| f.unwrap().path())
        .find(|p| p.is_dir())
        .unwrap();
    assert_eq!(
        fs::read_to_string(recovery.join("old.md.bak")).unwrap(),
        source
    );
    assert_eq!(
        fs::read_to_string(recovery.join("other.md.bak")).unwrap(),
        "[[old]] [go](old.md)"
    );
    assert_eq!(fixture.machine(0, &["check-links"])["issues"], json!([]));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn rename_refuses_case_variants_of_excluded_paths() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let dir = &fixture.0;
    for (name, text) in [("old.md", "# Original"), ("other.md", "[[old]]")] {
        fs::write(dir.join(name), text).unwrap();
        fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o600)).unwrap();
    }
    for name in ["OLD.md", "OTHER.md", "NEW.md"] {
        fs::write(dir.join("templates.yaml"), format!("exclude: [{name}]\n")).unwrap();
        let result = fixture
            .configured_cli(&["rename", "old.md", "new.md"])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(3), "{name}: {result:?}");
        assert!(!dir.join("new.md").exists());
        assert_eq!(fs::read_to_string(dir.join("other.md")).unwrap(), "[[old]]");
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn rename_refuses_unsupported_or_ambiguous_inputs_without_writes() {
    let fixture = Fixture::new();
    let args = ["rename", "old.md", "new.md"];
    let root = &fixture.0;
    fs::write(root.join("old.md"), "# Title").unwrap();
    for text in [
        "[[missing]]",
        "[relative](./old.md)",
        "[alias][ref]\n\n[ref]: old.md",
        "[[old|alias]]",
        "[[old#missing]]",
    ] {
        fs::write(root.join("other.md"), text).unwrap();
        assert_eq!(fixture.cli(&args).status.code(), Some(3), "{text}");
        assert_eq!(fs::read_to_string(root.join("other.md")).unwrap(), text);
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }
    fs::write(root.join("other.md"), "[link](old.md)").unwrap();
    fs::hard_link(root.join("old.md"), root.join("hardlink")).unwrap();
    assert_eq!(fixture.cli(&args).status.code(), Some(3));
    fs::remove_file(root.join("hardlink")).unwrap();
    std::os::unix::fs::symlink("other.md", root.join("new.md")).unwrap();
    assert_eq!(fixture.cli(&args).status.code(), Some(3));
    assert_eq!(fixture.machine(2, &args)["code"], "usage");
    assert_eq!(fs::read_to_string(root.join("old.md")).unwrap(), "# Title");
}

#[test]
fn rename_plan_models_retargeting_ambiguity_and_external_renames_without_writes() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    for dir in ["x", "y"] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    let source = "[[old]] [note](x/old.md#title) [[new]] [external](https://example.com)";
    fs::write(root.join("a.md"), source).unwrap();
    fs::write(root.join("x/old.md"), "# Title").unwrap();
    fs::write(root.join("y/new.md"), "# Other").unwrap();
    let args = ["rename-plan", "x/old.md", "x/new.md"];
    let plan = fixture.machine(0, &args);
    assert_eq!(plan["from"], "x/old.md");
    assert_eq!(plan["to"], "x/new.md");
    assert_eq!(plan["links"].as_array().unwrap().len(), 3);
    assert_eq!(plan["links"][0]["before"]["path"], "x/old.md");
    assert_eq!(plan["links"][0]["after"]["code"], "missing_note");
    assert_eq!(plan["links"][1]["before"]["line"], 1);
    assert_eq!(plan["links"][2]["before"]["path"], "y/new.md");
    assert_eq!(plan["links"][2]["after"]["code"], "ambiguous_note");
    assert!(!root.join("x/new.md").exists());
    assert_eq!(
        fixture.machine(3, &["rename-plan", "x/old.md", "y/new.md"])["code"],
        "io"
    );
    assert_eq!(
        fixture.machine(2, &["rename-plan", "x/old.md", "../new.md"])["code"],
        "usage"
    );
    assert_eq!(
        fixture.machine(2, &["rename-plan", "x/old.md", "new.md", "--apply"])["code"],
        "usage"
    );
    fs::rename(root.join("x/old.md"), root.join("x/new.md")).unwrap();
    assert_eq!(fixture.machine(3, &args)["code"], "io");
    let reverse = fixture.machine(0, &["rename-plan", "x/new.md", "x/old.md"]);
    assert_eq!(reverse["links"][2]["before"]["code"], "ambiguous_note");
    assert_eq!(fs::read_to_string(root.join("a.md")).unwrap(), source);
    assert_eq!(
        fs::read_to_string(root.join("x/new.md")).unwrap(),
        "# Title"
    );
}

#[test]
fn check_links_reports_local_issues_and_observes_repairs() {
    let fixture = Fixture::new();
    for dir in ["deep", "other"] {
        fs::create_dir(fixture.0.join(dir)).unwrap();
    }
    let source = "[[leaf]]\r\n[missing](lost.md)\r\n[bad anchor](deep/leaf.md#missing)\r\n[[deep/leaf#Repeat]]\r\n[escape](../outside.md)\r\n[bad path](deep%2Fleaf.md)\r\n[external](https://example.invalid/notes.md)\r\n[attachment](file.pdf)\r\n[valid](deep/leaf.md#repeat-1)\r\n";
    fs::write(fixture.0.join("source.md"), source).unwrap();
    fs::write(fixture.0.join("deep/leaf.md"), "# Repeat\n\n# Repeat\n").unwrap();
    fs::write(fixture.0.join("other/leaf.md"), "# Other\n").unwrap();
    fs::write(fixture.0.join("-extra.md"), "[missing](extra.md)").unwrap();
    let report = fixture.machine(4, &["check-links", "source.md"]);
    assert_eq!(report["code"], "failed_check");
    let issues = json!([
        {"path":"source.md","line":1,"destination":"leaf","code":"ambiguous_note"},
        {"path":"source.md","line":2,"destination":"lost.md","code":"missing_note"},
        {"path":"source.md","line":3,"destination":"deep/leaf.md#missing","code":"missing_heading"},
        {"path":"source.md","line":4,"destination":"deep/leaf#Repeat","code":"ambiguous_heading"},
        {"path":"source.md","line":5,"destination":"../outside.md","code":"escapes_workspace"},
        {"path":"source.md","line":6,"destination":"deep%2Fleaf.md","code":"invalid_destination"},
    ]);
    assert_eq!(report["details"]["issues"], issues);
    let all = fixture.machine(4, &["check-links"]);
    let all = all["details"]["issues"].as_array().unwrap();
    assert_eq!(all.len(), 7);
    assert_eq!(all[0]["path"], "-extra.md");
    assert_eq!(&all[1..], issues.as_array().unwrap());
    let extra = fixture.machine(4, &["check-links", "--", "-extra.md"]);
    assert_eq!(extra["details"]["issues"], json!([all[0]]));
    assert_eq!(
        fixture.machine(3, &["check-links", "absent.md"])["code"],
        "io"
    );
    assert_eq!(
        fixture.machine(2, &["check-links", "../outside.md"])["code"],
        "usage"
    );
    assert_eq!(
        fixture.machine(0, &["validate", "source.md"])["diagnostics"],
        json!([])
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("source.md")).unwrap(),
        source
    );
    fs::write(fixture.0.join("extra.md"), "# Now present").unwrap();
    assert_eq!(
        fixture.machine(0, &["check-links", "--", "-extra.md"])["issues"],
        json!([])
    );
    assert_eq!(
        fs::read_to_string(fixture.0.join("-extra.md")).unwrap(),
        "[missing](extra.md)"
    );
}

#[test]
fn check_links_rejects_incomplete_workspace_scans() {
    let fixture = Fixture::new();
    fs::write(
        fixture.0.join("source.md"),
        "[heading](other.md#x)\n[[missing]]",
    )
    .unwrap();
    for unusable in [
        vec![0xff],
        b"---\nunterminated: header\n".to_vec(),
        format!(
            "---\nkey: {}\n---\n# X\n[[broken]]\n",
            "x".repeat(64 * 1024)
        )
        .into_bytes(),
    ] {
        fs::write(fixture.0.join("other.md"), unusable).unwrap();
        for args in [&["check-links"][..], &["check-links", "source.md"]] {
            let failure = fixture.machine(3, args);
            assert_eq!(failure["code"], "io");
            assert!(failure.get("details").is_none());
        }
    }
    fs::write(fixture.0.join("other.md"), "---\nkey: [\n---\n# X\n").unwrap();
    let issues = fixture.machine(4, &["check-links", "source.md"]);
    assert_eq!(
        issues["details"]["issues"],
        json!([{"path":"source.md","line":2,"destination":"missing","code":"missing_note"}])
    );
}

#[test]
fn skill_inventory_matches_recursive_help_and_examples_run() {
    const SKILL: &str = include_str!("../../../.opencode/skills/knowledge-management/SKILL.md");
    let fixture = Fixture::new();
    let top = String::from_utf8(fixture.cli(&["--help"]).stdout).unwrap();
    let commands: Vec<_> = top
        .split_once("\nCommands:\n")
        .unwrap()
        .1
        .lines()
        .take_while(|line| !line.is_empty())
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    let mut usage = std::collections::BTreeSet::new();
    let mut flags = std::collections::BTreeSet::new();
    for help in std::iter::once(top.clone()).chain(commands.iter().map(|command| {
        let output = fixture.cli(&[command, "--help"]);
        assert!(output.status.success(), "{command}");
        String::from_utf8(output.stdout).unwrap()
    })) {
        for line in help.lines().map(str::trim) {
            let invocation = line.strip_prefix("Usage: ").unwrap_or(line);
            if invocation.starts_with("igneous ") {
                usage.insert(invocation.to_owned());
            }
            if let Some((flag, _)) = line.split_once("  ") {
                if flag.starts_with("--") {
                    flags.insert(flag.to_owned());
                }
            }
        }
    }
    fs::create_dir_all(fixture.0.join("notes/papers")).unwrap();
    fs::write(
        fixture.0.join("notes/papers/example.md"),
        "---\ntags: [systems]\nyear: 2024\nstatus: unread\nauthors: [Ada Lovelace]\n---\n# Example",
    )
    .unwrap();
    // Git may check out Markdown with CRLF. Exercise both line endings
    // regardless of the test host or its Git configuration.
    let lf = SKILL.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    let config = skill_block(&lf, "### Templates", "```yaml")
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(fixture.0.join("templates.yaml"), format!("{config}\n")).unwrap();
    let mut examples = Vec::new();
    for skill in [&lf, &crlf] {
        let inventory = |heading| {
            skill_block(skill, heading, "```text")
                .map(str::to_owned)
                .collect::<std::collections::BTreeSet<_>>()
        };
        assert_eq!(usage, inventory("### Syntax"));
        assert_eq!(flags, inventory("### Options"));
        let json = skill_block(skill, "### Examples", "```json")
            .collect::<Vec<_>>()
            .join("\n");
        let parsed: Vec<Vec<String>> = serde_json::from_str(&json).unwrap();
        if examples.is_empty() {
            examples = parsed;
        } else {
            assert_eq!(examples, parsed);
        }
    }
    assert!(!examples.is_empty());
    for example in examples {
        let argv: Vec<_> = example.iter().map(String::as_str).collect();
        let (program, args) = argv.split_first().unwrap();
        assert_eq!(*program, "igneous");
        let output = fixture.configured_cli(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        if args.contains(&"--json") {
            let response: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(response["ok"], true);
        }
    }
    assert_eq!(
        fs::read_to_string(fixture.0.join("notes/Team notes.md")).unwrap(),
        "# Meeting\n\n## Notes\n"
    );
}

fn skill_block<'a>(skill: &'a str, heading: &str, fence: &str) -> impl Iterator<Item = &'a str> {
    let mut lines = skill.lines();
    assert!(
        lines.any(|line| line == heading),
        "missing skill section: {heading}"
    );
    assert!(
        lines.any(|line| line == fence),
        "missing code block in {heading}"
    );
    lines.take_while(|line| *line != "```")
}

#[test]
fn skill_offline_paper_workflow_creates_validates_and_retrieves_note() {
    const SKILL: &str = include_str!("../../../.opencode/skills/knowledge-management/SKILL.md");
    let fixture = Fixture::new();
    let notes = fixture.0.join("notes");
    fs::create_dir_all(notes.join("papers")).unwrap();
    let method = "---\ntags: [research/methods]\n---\n# Method reference\n";
    fs::write(notes.join("method.md"), method).unwrap();

    let edited_paper = skill_block(SKILL, "### Offline research workflow", "```markdown")
        .collect::<Vec<_>>()
        .join("\n");
    let config = skill_block(SKILL, "### Paper-note template", "```yaml")
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(fixture.0.join("templates.yaml"), format!("{config}\n")).unwrap();

    let discover = fixture.machine(0, &["--workspace", "notes", "tags"]);
    assert_eq!(discover["tags"], json!(["research/methods"]));
    let path = "papers/methods-study.md";
    let create = || {
        fixture
            .configured_cli(&["--workspace", "notes", "--json", "new", "paper", path])
            .output()
            .unwrap()
    };
    let output = create();
    assert!(output.status.success(), "{output:?}");
    let created: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(created["data"]["path"], path);
    assert_eq!(
        fs::read_to_string(notes.join(path)).unwrap(),
        "---\ntags: [research/papers]\n---\n\n## Summary\n\n## Evidence\n\n## Limitations\n\n## Open questions\n\n## Sources\n"
    );
    let draft = fixture.machine(0, &["--workspace", "notes", "validate", path]);
    assert_eq!(draft["diagnostics"], json!([]));

    // Model the explicit editor step using exactly the Markdown shown in the skill.
    fs::write(notes.join(path), &edited_paper).unwrap();
    let validation = fixture.machine(0, &["--workspace", "notes", "validate", path]);
    assert_eq!(validation["diagnostics"], json!([]));
    let inspection = fixture.machine(0, &["--workspace", "notes", "inspect", path]);
    assert_eq!(
        inspection["metadata"],
        json!({"title": "Methods study", "status": "unread", "tags": ["research/methods"]})
    );
    let search = fixture.machine(
        0,
        &[
            "--workspace",
            "notes",
            "search",
            "Methods study",
            "--status",
            "unread",
            "--tag-all",
            "research/methods",
        ],
    );
    assert_eq!(
        search["documents"],
        json!([{"path": path, "title": "Methods study", "tags": ["research/methods"]}])
    );
    let related = fixture.machine(0, &["--workspace", "notes", "related", path]);
    assert_eq!(
        related["related"],
        json!([{
            "path": "method.md", "score": 3, "shared_tags": ["research/methods"],
            "outgoing": true, "incoming": false
        }])
    );
    let retry = create();
    assert_eq!(retry.status.code(), Some(3), "{retry:?}");
    assert_eq!(fs::read_to_string(notes.join(path)).unwrap(), edited_paper);
    assert_eq!(fs::read_to_string(notes.join("method.md")).unwrap(), method);
}

#[cfg(unix)]
#[test]
fn unreadable_notes_make_workspace_wide_results_fail() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    let note = fixture.0.join("locked.md");
    fs::write(&note, "---\ntags: [archived]\n---\n# Locked").unwrap();
    fs::write(
        fixture.0.join("source.md"),
        "---\ntags: [paper]\n---\n[locked](locked.md)",
    )
    .unwrap();
    fs::set_permissions(&note, fs::Permissions::from_mode(0o000)).unwrap();
    // Privileged test runners may still be able to read mode-000 files.
    if fs::read(&note).is_err() {
        for command in ["list", "graph", "tags", "refresh", "validate"] {
            assert_eq!(fixture.machine(3, &[command])["code"], "io");
        }
        assert_eq!(fixture.machine(3, &["inspect", "locked.md"])["code"], "io");
        assert_eq!(fixture.machine(3, &["related", "source.md"])["code"], "io");
        assert_eq!(
            fixture.machine(3, &["grep", "locked", "--tag-all", "paper"])["code"],
            "io"
        );
        assert_eq!(fixture.machine(4, &["doctor"])["code"], "failed_check");
    }
}

#[test]
fn read_only_workflow_filters_inspects_validates_and_refreshes() {
    let fixture = Fixture::new();
    let root = fixture.0.join("shared notes");
    fs::create_dir_all(root.join("papers")).unwrap();
    let paper = "---\r\ntitle: Wind\r\ntags: [paper, systems, paper]\r\nunknown: {reviewed: false}\r\n---\r\n# Wind\r\n";
    fs::write(root.join("papers/風.md"), paper).unwrap();
    fs::write(root.join("bad.md"), "---\na: 1\na: 2\n---").unwrap();
    fs::write(root.join("-untagged.md"), "# Unlabeled").unwrap();
    fs::write(root.join("old.md"), "---\ntags: [paper, archived]\n---\n").unwrap();
    let run = |status, args: &[&str]| {
        let mut argv = vec!["--workspace", "shared notes"];
        argv.extend_from_slice(args);
        fixture.machine(status, &argv)
    };
    assert_eq!(run(0, &["doctor"])["checks"][0]["ok"], true);
    assert_eq!(run(0, &["refresh"]), json!({"documents": 4}));
    assert_eq!(
        run(
            0,
            &[
                "list",
                "--tag-all",
                "paper",
                "--tag-any",
                "systems",
                "--tag-any",
                "archived",
                "--exclude-tag",
                "archived"
            ]
        ),
        json!({"documents": [{"path":"papers/風.md","title":"Wind","tags":["paper","systems"]}]})
    );
    assert_eq!(
        run(0, &["list", "--tag-any", "absent"]),
        json!({"documents":[]})
    );
    assert_eq!(
        run(0, &["tags"]),
        json!({"tags":["archived","paper","systems"]})
    );
    let inspected = run(0, &["inspect", "papers/風.md"]);
    assert_eq!(inspected["metadata"]["unknown"]["reviewed"], false);
    assert_eq!(inspected["diagnostics"][0]["code"], "duplicate_tag");
    assert_eq!(
        run(0, &["inspect", "--", "-untagged.md"])["metadata"],
        json!({})
    );
    assert_eq!(
        run(0, &["validate", "papers/風.md"])["diagnostics"][0]["severity"],
        "warning"
    );
    assert_eq!(run(0, &["inspect", "bad.md"])["metadata"], Value::Null);
    let invalid = run(4, &["validate"]);
    assert_eq!(invalid["code"], "invalid_document");
    assert_eq!(invalid["details"]["diagnostics"][0]["line"], 3);
    assert_eq!(invalid["details"]["diagnostics"][0]["column"], 1);
    for args in [
        &["inspect", "../outside.md"][..],
        &["list", "--tag-all"],
        &["tags", "--tag-any", "x"],
    ] {
        assert_eq!(run(2, args)["code"], "usage");
    }
    assert_eq!(run(3, &["inspect", "missing.md"])["code"], "io");
    assert_eq!(
        fs::read(root.join("papers/風.md")).unwrap(),
        paper.as_bytes()
    );
    assert!(!root.join(".igneous").exists());

    fs::write(root.join("swap.tmp"), "---\ntags: [new]\n---").unwrap();
    fs::rename(root.join("swap.tmp"), root.join("old.md")).unwrap();
    assert_eq!(
        run(0, &["list", "--tag-all", "new"])["documents"][0]["path"],
        "old.md"
    );
}

#[test]
fn label_search_tracks_exact_nested_tags_across_refresh() {
    let fixture = Fixture::new();
    let note = fixture.0.join("nested.md");
    fs::write(fixture.0.join("base.md"), "---\ntags: [systems]\n---\n").unwrap();
    fs::write(&note, "---\ntags: [systems/io, systems/io]\n---\n").unwrap();
    assert_eq!(
        fixture.machine(0, &["tags"]),
        json!({"tags":["systems","systems/io"]})
    );
    assert_eq!(
        fixture.machine(
            0,
            &[
                "list",
                "--tag-all",
                "systems/io",
                "--tag-all",
                "systems/io",
                "--tag-any",
                "unknown",
                "--tag-any",
                "systems/io",
                "--tag-any",
                "systems/io",
            ],
        ),
        json!({"documents":[{"path":"nested.md","title":"nested","tags":["systems/io"]}]})
    );
    assert_eq!(
        fixture.machine(0, &["list", "--tag-all", "systems"]),
        json!({"documents":[{"path":"base.md","title":"base","tags":["systems"]}]})
    );
    assert_eq!(
        fixture.machine(0, &["list", "--tag-any", "unknown"]),
        json!({"documents":[]})
    );

    let replacement = "---\ntags: [systems/storage]\n---\n";
    let swap = fixture.0.join("swap.tmp");
    fs::write(&swap, replacement).unwrap();
    fs::remove_file(&note).unwrap();
    fs::rename(swap, &note).unwrap();
    assert_eq!(fixture.machine(0, &["refresh"]), json!({"documents":2}));
    assert_eq!(
        fixture.machine(0, &["tags"]),
        json!({"tags":["systems","systems/storage"]})
    );
    assert_eq!(
        fixture.machine(0, &["list", "--tag-all", "systems/io"]),
        json!({"documents":[]})
    );
    assert_eq!(
        fixture.machine(0, &["list", "--tag-all", "systems/storage"]),
        json!({"documents":[{"path":"nested.md","title":"nested","tags":["systems/storage"]}]})
    );
    assert_eq!(fs::read_to_string(note).unwrap(), replacement);
}

#[test]
fn graph_filters_a_directed_snapshot_without_changing_notes() {
    let fixture = Fixture::new();
    let empty = json!({"nodes":[],"edges":[]});
    assert_eq!(fixture.machine(0, &["graph"]), empty);

    let notes = [
        ("風.md", "---\ntags: [paper, read, systems]\n---\n# Isolated"),
        (
            "a.md",
            "---\ntags: [paper, read, systems]\n---\n[b](b.md) [archived](c.md) [missing](missing.md)",
        ),
        ("b.md", "---\ntags: [paper, read, io]\n---\n[a](a.md)"),
        (
            "c.md",
            "---\ntags: [paper, read, systems, archived]\n---\n",
        ),
        ("d.md", "---\ntags: [paper, read, io, draft]\n---\n[a](a.md)"),
        ("e.md", "---\ntags: [paper, systems]\n---\n"),
        ("f.md", "---\ntags: [paper, read, Systems]\n---\n"),
        ("g.md", "# Untagged"),
    ];
    for (path, source) in notes {
        fs::write(fixture.0.join(path), source).unwrap();
    }

    assert_eq!(
        fixture.machine(
            0,
            &[
                "--workspace",
                ".",
                "graph",
                "--tag-all",
                "paper",
                "--tag-all",
                "read",
                "--tag-any",
                "systems",
                "--tag-any",
                "io",
                "--exclude-tag",
                "archived",
                "--exclude-tag",
                "draft",
            ],
        ),
        json!({
            "nodes":["a.md","b.md","風.md"],
            "edges":[{"from":"a.md","to":"b.md"},{"from":"b.md","to":"a.md"}],
        }),
    );
    assert_eq!(fixture.machine(0, &["graph", "--tag-any", "absent"]), empty);
    assert_eq!(
        fixture.machine(0, &["graph"]),
        json!({
            "nodes":["a.md","b.md","c.md","d.md","e.md","f.md","g.md","風.md"],
            "edges":[
                {"from":"a.md","to":"b.md"},{"from":"a.md","to":"c.md"},
                {"from":"b.md","to":"a.md"},{"from":"d.md","to":"a.md"},
            ],
        }),
    );
    let output = fixture.cli(&["graph"]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.lines().any(|line| line.trim() == "風.md"));
    assert!(text.lines().any(|line| line.trim() == "a.md -> c.md"));
    assert!(!text.contains("c.md -> a.md"));
    for args in [
        &["graph", "--tag-all"][..],
        &["graph", "--tag-any", " spaced "],
        &["graph", "--exclude-tag", ""],
        &["graph", "unexpected"],
    ] {
        assert_eq!(fixture.machine(2, args)["code"], "usage");
    }
    for (path, source) in notes {
        assert_eq!(fs::read(fixture.0.join(path)).unwrap(), source.as_bytes());
    }
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), notes.len());
}

#[test]
fn implicit_workspace_uses_the_nearest_vault_and_explicit_root_wins() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join(".igneous")).unwrap();
    fs::create_dir(fixture.0.join("sub")).unwrap();
    fs::write(fixture.0.join("root.md"), "# Root").unwrap();
    fs::write(fixture.0.join("sub/sub.md"), "# Sub").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_igneous"))
            .current_dir(fixture.0.join("sub"))
            .env_remove("IGNEOUS_CONFIG")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    assert_eq!(run(&["--json", "refresh"])["data"]["documents"], 2);
    assert_eq!(
        run(&["--workspace", ".", "--json", "refresh"])["data"]["documents"],
        1
    );
}

#[test]
fn duplicates_groups_explicit_fields_without_modifying_notes() {
    let fixture = Fixture::new();
    let scan = || fixture.machine(0, &["duplicates"]);
    assert_eq!(scan(), json!({"groups":[],"skipped":[]}));
    let notes = [
        (
            "a.md",
            "---\ndoi: 10.1234/Test\nidentifier: ' ARXIV:1234.5 '\ntitle: Wind  ÉTUDES\n---\n",
        ),
        (
            "b.md",
            "---\ndoi: HTTPS://doi.org/10.1234/TEST\nidentifier: arxiv:1234.5\ntitle: Other\n---\n",
        ),
        ("c.md", "---\ndoi: 'doi: 10.1234/test'\n---\n"),
        (
            "d.md",
            "---\ndoi: 10.1234/different\ntitle: wind études\n---\n",
        ),
        ("Other.md", "No metadata"),
        ("bad.md", "---\ntitle: Other\ntitle: Other\n---\n"),
        (
            "x.md",
            "---\ndoi: pending\nidentifier: []\ntitle: ' '\n---\n",
        ),
        (
            "y.md",
            "---\ndoi: pending\nidentifier: []\ntitle: ' '\n---\n",
        ),
    ];
    for (name, source) in notes {
        fs::write(fixture.0.join(name), source).unwrap();
    }
    assert_eq!(
        scan(),
        json!({"groups":[
        {"field":"doi","value":"10.1234/test","paths":["a.md","b.md","c.md"]},
        {"field":"identifier","value":"arxiv:1234.5","paths":["a.md","b.md"]},
        {"field":"title","value":"wind études","paths":["a.md","d.md"]}],
        "skipped":["bad.md"]})
    );
    assert_eq!(fixture.machine(2, &["duplicates", "a.md"])["code"], "usage");
    for (name, source) in notes {
        assert_eq!(fs::read_to_string(fixture.0.join(name)).unwrap(), source);
    }
    fs::remove_file(fixture.0.join("a.md")).unwrap();
    assert_eq!(scan()["groups"].as_array().unwrap().len(), 1);
}

#[test]
fn bibliography_verified_records_only() {
    let fixture = Fixture::new();
    let scan = || fixture.machine(0, &["bibliography"]);
    assert_eq!(scan()["entries"], json!([]));
    let fields = "title: '[Été](url) <tag> & \\input{bad} #_%$~^'\nauthors: ['Li *', '李']\nyear: 2024\ndoi: 10.1/a_b\nsource_url: https://example.org/a?q=1&x=2\n";
    let note = format!("---\ncitation_verified: true\n{fields}---\n");
    fs::write(fixture.0.join("b.md"), &note).unwrap();
    fs::write(fixture.0.join("a.md"), format!("---\n{fields}---\n")).unwrap();
    fs::write(
        fixture.0.join("c.md"),
        "---\ncitation_verified: true\ntitle: Missing\n---\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("d.md"),
        "---\ncitation_verified: true\ntitle: Study\nauthors: [Jo]\nyear: 2025\n---\n",
    )
    .unwrap();
    let result = scan();
    assert_eq!(result, scan());
    assert_eq!(result["skipped"], json!(["a.md", "c.md"]));
    assert_eq!(result["entries"][1], "- Jo (2025). Study.");
    let line = result["entries"][0].as_str().unwrap();
    assert!(line.contains(r"Li \*, 李 (2024). \[Été\]\(url\) \<tag\>"));
    let export = fixture.machine(0, &["bibliography", "--bibtex"]);
    let bib = export["entries"][0].as_str().unwrap();
    assert!(
        bib.contains(r"\textbackslash{}input\textbraceleft{}bad\textbraceright{} \#\_\%\$\textasciitilde{}\textasciicircum{}")
    );
    let imported = fixture.machine(0, &["import-bibtex", bib]);
    let mut expected = fixture.machine(0, &["inspect", "b.md"])["metadata"].clone();
    expected
        .as_object_mut()
        .unwrap()
        .remove("citation_verified");
    assert_eq!(imported, json!({"key":"note1","metadata":expected}));
    assert_eq!(fs::read_to_string(fixture.0.join("b.md")).unwrap(), note);
}

#[test]
fn bibliography_rejects_unsupported_input() {
    let fixture = Fixture::new();
    for text in [
        "",
        "@misc{x,title={T}}",
        "@misc{x,author={A},year={2022},title={T},title={F}}",
        "@misc{x,author={A},year={2022},title={T}} extra",
        r"@misc{x,author={A},year={2022},title={\input{bad}}}",
        "@misc{x,author={A},year={0000},title={T}}",
        "@misc{x,author={A},year={2022},title={T},extra={y}}",
    ] {
        assert_eq!(
            fixture.machine(2, &["import-bibtex", text])["code"],
            "usage"
        );
    }
    assert_eq!(
        fixture.machine(2, &["bibliography", "--bibtex", "--bibtex"])["code"],
        "usage"
    );
}

#[test]
fn bibliography_unbalanced_braces_stay_inside_fields() {
    let fixture = Fixture::new();
    let source = "---\ncitation_verified: true\ntitle: 'A } brace'\nauthors: ['B { Smith']\nyear: 2024\n---\n";
    fs::write(fixture.0.join("paper.md"), source).unwrap();
    let report = fixture.machine(0, &["bibliography", "--bibtex"]);
    let line = report["entries"][0].as_str().unwrap();
    assert_eq!(
        line,
        r"@misc{note1, title={A \textbraceright{} brace}, author={B \textbraceleft{} Smith}, year={2024}}"
    );
    let draft = fixture.machine(0, &["import-bibtex", line]);
    assert_eq!(
        draft["metadata"],
        json!({"title":"A } brace","authors":["B { Smith"],"year":2024})
    );
}

#[test]
fn graph_orphans_ignore_self_links_but_count_hidden_neighbors() {
    let fixture = Fixture::new();
    for (name, body) in [
        ("self.md", "[self](self.md)"),
        ("alone.md", ""),
        ("source.md", "---\ntags: [read]\n---\n[target](target.md)"),
        ("target.md", ""),
    ] {
        fs::write(fixture.0.join(name), body).unwrap();
    }
    assert_eq!(
        fixture.machine(0, &["graph", "--orphans"]),
        json!({"nodes":["alone.md","self.md"],"edges":[{"from":"self.md","to":"self.md"}]})
    );
    assert_eq!(
        fixture.machine(0, &["graph", "--orphans", "--tag-any", "read"])["nodes"],
        json!([])
    );
}

#[test]
fn graph_neighborhood_prefers_shortest_distance_then_path_with_cycles() {
    let fixture = Fixture::new();
    for (name, body) in [
        ("a.md", "[f](f.md)"),
        ("b.md", "[z](z.md)"),
        ("c.md", "[z](z.md)"),
        ("f.md", "[a](a.md)"),
        ("z.md", "[f](f.md) [c](c.md)"),
    ] {
        fs::write(fixture.0.join(name), body).unwrap();
    }
    let scan = |extra: &[&str]| {
        fixture.machine(0, &[&["graph", "--center", "z.md"][..], extra].concat())["nodes"].clone()
    };
    assert_eq!(scan(&[]), json!(["b.md", "c.md", "f.md", "z.md"]));
    assert_eq!(
        scan(&["--depth", "2"]),
        json!(["a.md", "b.md", "c.md", "f.md", "z.md"])
    );
    assert_eq!(
        scan(&["--depth", "10", "--limit", "3"]),
        json!(["b.md", "c.md", "z.md"])
    );
    assert_eq!(scan(&["--limit", "1"]), json!(["z.md"]));
    for args in [
        &["--depth", "1"][..],
        &["--center", "z.md", "--depth", "0"],
        &["--center", "z.md", "--limit", "-1"],
        &["--orphans", "--center", "z.md"],
        &["--limit", "2"],
        &["--center", "z.md", "--depth", "1", "--depth", "2"],
    ] {
        assert_eq!(
            fixture.machine(2, &[&["graph"][..], args].concat())["code"],
            "usage"
        );
    }
    assert_eq!(
        fixture.machine(3, &["graph", "--center", "z.md", "--tag-all", "missing"])["code"],
        "io"
    );
}

#[test]
fn graph_unresolved_is_separate_and_recomputed() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("a.md"), "[bad](b.md) [[topic]]").unwrap();
    for dir in ["x", "y"] {
        fs::create_dir(fixture.0.join(dir)).unwrap();
        fs::write(fixture.0.join(dir).join("topic.md"), "").unwrap();
    }
    let args = ["graph", "--unresolved"];
    let data = fixture.machine(0, &args);
    assert_eq!(data["edges"], json!([]));
    assert_eq!(data["unresolved"][0]["code"], "missing_note");
    assert_eq!(data["unresolved"][1]["code"], "ambiguous_note");
    let human = String::from_utf8(fixture.cli(&args).stdout).unwrap();
    assert!(human.contains("a.md:1 -?> b.md [missing_note]"));
    fs::write(fixture.0.join("b.md"), "").unwrap();
    fs::remove_file(fixture.0.join("x/topic.md")).unwrap();
    assert_eq!(fixture.machine(0, &args)["unresolved"], json!([]));
}

#[test]
fn graph_export_repeats_bytes_on_cycles_and_reports_closed_output() {
    let fixture = Fixture::new();
    for (name, source) in [("a.md", "[b](b.md)"), ("b.md", "[a](a.md)")] {
        fs::write(fixture.0.join(name), source).unwrap();
    }
    let args = ["--json", "graph"];
    let first = fixture.cli(&args);
    assert!(first.status.success());
    assert_eq!(first.stdout, fixture.cli(&args).stdout);
    // An inherited pipe can still accept a small write after the reader
    // exits on Windows. Use a real handle without write access there.
    #[cfg(windows)]
    let writer = fs::File::open(fixture.0.join("a.md")).unwrap();
    #[cfg(not(windows))]
    let writer = {
        // Wait until the reader exits so the exporter sees a broken pipe
        // independent of the scheduler and the platform's pipe capacity.
        let mut reader = fixture
            .configured_cli(&["--version"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let writer = reader.stdin.take().unwrap();
        assert!(reader.wait().unwrap().success());
        writer
    };
    let status = fixture
        .configured_cli(&args)
        .env_remove("IGNEOUS_CONFIG")
        .stdout(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
    assert_eq!(
        fs::read_to_string(fixture.0.join("a.md")).unwrap(),
        "[b](b.md)"
    );
}

#[test]
fn weighted_papers_distinguish_broad_labels_links_and_shared_references() {
    let fixture = Fixture::new();
    for (file, tags, refs, text) in [
        ("a.md", "paper, niche", "A, A, B", "[link](b.md)"),
        ("b.md", "paper, niche", "A, A", ""),
        ("c.md", "paper", "B", ""),
        ("d.md", "paper", "42", ""),
    ] {
        fs::write(
            fixture.0.join(file),
            format!("---\ntags: [{tags}]\nreferences: [{refs}]\n---\n{text}"),
        )
        .unwrap();
    }
    let query = |weights| fixture.machine(0, &["related", "a.md", "--weights", weights]);
    assert_eq!(
        query("2,1,1,0")["related"][0]["shared_references"],
        json!(["A"])
    );
    let result = query("2,3,0,4");
    let rows = result["related"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["path"], "b.md");
    assert_eq!(rows[0]["score"], 9);
    assert_eq!(rows[0]["shared_references"], json!(["A"]));
    assert_eq!(rows[0]["broad_tags"], json!(["paper"]));
    assert_eq!(rows[1]["score"], 4);
    assert_eq!(query("0,0,1,0")["related"].as_array().unwrap().len(), 3);
    assert_eq!(query("0,0,0,0")["related"], json!([]));
    for bad in ["1,2,3", "1,2,3,4,5", "1,-1,0,2", "1,2,256,1"] {
        assert_eq!(
            fixture.machine(2, &["related", "a.md", "--weights", bad])["code"],
            "usage"
        );
    }
    assert_eq!(
        fixture.machine(0, &["related", "a.md"])["related"][0]["score"],
        4
    );
}
