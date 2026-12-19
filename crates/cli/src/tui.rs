use std::ffi::OsStr;
use std::io::{self, Stdout, Write};
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::Stdio;

use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::{Color, Print, ResetColor, SetForegroundColor};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};
use igneous_core::graph::{Edge, Graph};
use igneous_core::index::{Document, Index};
use igneous_core::metadata_sort::MetadataSort;
use igneous_core::workspace::Workspace;

use crate::{graph_matrix::Matrix, handoff, media::Kitty};
use igneous_core::preview::{self, Block};

const PREVIEW_BYTES: u16 = 16 * 1024;
const LABEL_COLORS: [Color; 6] = [
    Color::Cyan,
    Color::Green,
    Color::Yellow,
    Color::Blue,
    Color::Magenta,
    Color::Red,
];

const LIGHT_BACKGROUND: [Color; 6] = [
    Color::DarkCyan,
    Color::DarkGreen,
    Color::DarkYellow,
    Color::DarkBlue,
    Color::DarkMagenta,
    Color::DarkRed,
];

struct Screen {
    output: Stdout,
    painted: Option<Kitty>,
    #[cfg(windows)]
    console_modes: [(u32, crossterm_winapi::ConsoleMode); 2],
}

impl Screen {
    fn enter() -> io::Result<Self> {
        #[cfg(windows)]
        let console_modes = {
            use crossterm_winapi::{ConsoleMode, Handle};

            let input = ConsoleMode::from(Handle::current_in_handle()?);
            let output = ConsoleMode::from(Handle::current_out_handle()?);
            [(input.mode()?, input), (output.mode()?, output)]
        };
        terminal::enable_raw_mode()?;
        let mut screen = Self {
            output: io::stdout(),
            painted: None,
            #[cfg(windows)]
            console_modes,
        };
        execute!(screen.output, EnterAlternateScreen, Hide)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if let Some(kitty) = self.painted.take() {
            let _ = kitty.clear(&mut self.output);
        }
        let _ = execute!(self.output, ResetColor, Show, LeaveAlternateScreen);
        #[cfg(unix)]
        let _ = terminal::disable_raw_mode();
        // Crossterm's Windows cleanup enables cooked flags rather than
        // restoring the input mode the caller used to launch the browser.
        #[cfg(windows)]
        for (previous, mode) in &self.console_modes {
            let _ = mode.set_mode(*previous);
        }
    }
}

#[derive(Default)]
struct Browser {
    graph: bool,
    grouped: bool,
    selected: usize,
    link_offset: usize,
    matrix: Option<Matrix>,
    legend: Option<usize>,
    preview: Option<Preview>,
    status: Option<String>,
}

struct View<'a> {
    graph: Graph<'a>,
    title: String,
    sort: Option<MetadataSort<'a>>,
    sorted: Option<Vec<&'a Document>>,
    grouped: Vec<&'a Document>,
    labels: Vec<(Option<&'a str>, usize)>,
}

impl<'a> View<'a> {
    fn new(graph: Graph<'a>, title: impl Into<String>, sort: Option<MetadataSort<'a>>) -> Self {
        let groups = graph.groups();
        let sorted = sort.map(|sort| {
            let mut notes = graph.nodes.clone();
            sort.sort(&mut notes);
            notes
        });
        Self {
            graph,
            title: title.into(),
            sort,
            sorted,
            labels: groups
                .iter()
                .map(|(&label, notes)| (label, notes.len()))
                .collect(),
            grouped: groups.into_values().flatten().collect(),
        }
    }

    fn narrowed(
        &self,
        key: KeyCode,
        note: Option<&Document>,
    ) -> Result<Option<Self>, &'static str> {
        if key == KeyCode::Char('x') {
            return Ok(None);
        }
        let note = note.ok_or("No note selected")?;
        if key == KeyCode::Char('d') {
            return self
                .graph
                .one_hop(&note.path)
                .map(|graph| {
                    Some(Self::new(
                        graph,
                        format!("Local graph: {}", note.path),
                        self.sort,
                    ))
                })
                .ok_or("Center is not in the graph");
        }
        let label = note.primary_label().ok_or("Selected note has no labels")?;
        let filtered = self
            .graph
            .subset(|document| document.tags.iter().any(|tag| tag == label));
        Ok(Some(Self::new(
            filtered,
            format!("Graph tag: {label}"),
            self.sort,
        )))
    }
}

struct Preview {
    path: String,
    source: String,
    hints: preview::Preview,
    reader: bool,
    image: Option<usize>,
    png: Option<Vec<u8>>,
    offset: usize,
}

impl Preview {
    fn open(workspace: &Workspace, path: &str) -> Self {
        let source = match workspace.read_note_prefix(Path::new(path), PREVIEW_BYTES) {
            Ok((bytes, truncated)) => {
                let mut source = String::from_utf8_lossy(&bytes).into_owned();
                if truncated {
                    source.push_str("\n[Preview truncated]");
                }
                source
            }
            Err(error) => format!("Preview unavailable: {error}"),
        };
        Self {
            path: path.into(),
            hints: preview::analyze(&source),
            reader: false,
            image: None,
            png: None,
            source,
            offset: 0,
        }
    }
}

pub fn run(
    workspace: &Workspace,
    graph: Graph<'_>,
    sort: Option<MetadataSort<'_>>,
    no_color: bool,
    editor: &OsStr,
    server: Option<&OsStr>,
) -> io::Result<()> {
    let use_color = !no_color && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    let colors = if std::env::var("IGNEOUS_THEME").as_deref() == Ok("light") {
        &LIGHT_BACKGROUND
    } else {
        &LABEL_COLORS
    };
    let mut dimensions = terminal::size()?;
    #[cfg(unix)]
    let mut interrupts = signal_hook::iterator::Signals::new([
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
    ])?;
    let mut screen = Screen::enter()?;
    let mut browser = Browser::default();
    let base = View::new(graph, "Graph", sort);
    let mut scope = None;
    loop {
        let view = scope.as_ref().unwrap_or(&base);
        let nodes = browser.displayed_nodes(view);
        if let Some(kitty) = screen.painted.take() {
            kitty.clear(&mut screen.output)?;
        }
        browser.draw(
            &mut screen.output,
            view,
            dimensions,
            use_color.then_some(colors),
        )?;
        if let Some(bytes) = browser.preview.as_ref().and_then(|p| p.png.as_deref()) {
            let (w, h) = dimensions;
            if w >= 18 && h >= 6 {
                if let Some(kitty) = Kitty::detect() {
                    screen.painted = Some(kitty);
                    queue!(screen.output, MoveTo(0, 2))?;
                    kitty.paint(&mut screen.output, bytes, w - 1, h - 3)?;
                    screen.output.flush()?;
                }
            }
        }

        loop {
            #[cfg(unix)]
            if let Some(signal) = interrupts.pending().next() {
                drop(screen);
                return signal_hook::low_level::emulate_default_handler(signal);
            }
            if !event::poll(std::time::Duration::from_millis(100))? {
                #[cfg(windows)]
                {
                    // The default console mode need not report window resize
                    // events, and a viewport change can leave the buffer intact.
                    let viewport = terminal::size()?;
                    if dimensions != viewport {
                        dimensions = viewport;
                        break;
                    }
                }
                continue;
            }
            match event::read()? {
                Event::Resize(..) => {
                    // Windows resize events report the backing buffer size.
                    dimensions = terminal::size()?;
                    break;
                }
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if key.code == KeyCode::Char('q')
                        || (key.code == KeyCode::Char('c')
                            && key.modifiers.contains(KeyModifiers::CONTROL))
                    {
                        return Ok(());
                    }
                    browser.status = None;
                    if matches!(key.code, KeyCode::Char('o' | 'O')) {
                        let open_link = key.code == KeyCode::Char('O');
                        let command = browser
                            .handoff_location(open_link, workspace, &view.graph, nodes)
                            .and_then(|(path, line)| {
                                let relative = Path::new(path);
                                workspace
                                    .read_note_prefix(relative, 0)
                                    .map_err(|error| format!("Cannot open note: {error}"))?;
                                let filename = workspace.root().join(relative);
                                handoff::command(editor, server, &filename, line)
                                    .map_err(|error| format!("Cannot prepare editor: {error}"))
                            });
                        match command {
                            Ok(mut command) => {
                                drop(screen);
                                if server.is_some() {
                                    command
                                        .stdin(Stdio::null())
                                        .stdout(Stdio::null())
                                        .stderr(Stdio::null());
                                }
                                browser.status = match command.status() {
                                    Ok(status) if status.success() => None,
                                    Ok(status) => Some(format!("Editor exited with {status}")),
                                    Err(error) => Some(format!("Could not start editor: {error}")),
                                };
                                dimensions = terminal::size()?;
                                screen = Screen::enter()?;
                            }
                            Err(message) => browser.status = Some(message),
                        }
                    } else if browser.graph
                        && browser.preview.is_none()
                        && browser.legend.is_none()
                        && browser.matrix.is_none()
                        && matches!(key.code, KeyCode::Char('d' | 'f' | 'x'))
                    {
                        let note = nodes.get(browser.selected).copied();
                        match view.narrowed(key.code, note) {
                            Ok(next) => {
                                scope = next;
                                browser.reselect(scope.as_ref().unwrap_or(&base), note);
                                browser.link_offset = 0;
                            }
                            Err(message) => browser.status = Some(message.into()),
                        }
                    } else {
                        browser.input(key.code, workspace, view, use_color);
                    }
                    break;
                }
                _ => {}
            }
        }
    }
}

impl Browser {
    fn handoff_location<'a>(
        &self,
        open_link: bool,
        workspace: &Workspace,
        graph: &Graph<'a>,
        nodes: &[&'a Document],
    ) -> Result<(&'a str, Option<NonZeroUsize>), String> {
        if self.legend.is_some() {
            return Err("Close the legend before opening a note".into());
        }
        let note = if let Some(preview) = &self.preview {
            nodes.iter().copied().find(|note| note.path == preview.path)
        } else {
            nodes.get(self.selected).copied()
        }
        .ok_or("No note selected")?;
        if !open_link {
            return Ok((&note.path, None));
        }
        if !self.graph || self.preview.is_some() {
            return Err("Open a link from the graph view".into());
        }
        let links = outgoing(graph, Some(note));
        let edge = if let Some(matrix) = &self.matrix {
            let (_, column) = matrix.selection();
            nodes
                .get(column)
                .and_then(|target| links.iter().find(|edge| edge.to == target.path))
        } else {
            links.get(self.link_offset)
        }
        .ok_or("No outgoing link selected")?;
        // A path remains useful as a preview key, but heading lines and
        // resolved destinations can change after the browser was opened.
        let fresh = Index::build(workspace, &[])
            .map_err(|error| format!("Could not refresh the selected link: {error}"))?;
        let mut locations = fresh
            .links()
            .outgoing(&note.path)
            .iter()
            .filter_map(|link| link.target.as_ref().ok())
            .filter(|target| target.path == edge.to)
            .map(|target| target.heading_line);
        let line = locations
            .next()
            .ok_or("The selected link changed or no longer resolves; reopen the browser")?;
        if locations.any(|other| other != line) {
            return Err(
                "Link has multiple destinations in the note; select the note to open it".into(),
            );
        }
        Ok((edge.to, line.and_then(NonZeroUsize::new)))
    }

    fn displayed_nodes<'a, 'b>(&self, view: &'a View<'b>) -> &'a [&'b Document] {
        match (self.graph, self.grouped) {
            (true, true) => &view.grouped,
            (true, false) => &view.graph.nodes,
            (false, _) => view.sorted.as_deref().unwrap_or(&view.graph.nodes),
        }
    }

    fn reselect(&mut self, view: &View<'_>, note: Option<&Document>) {
        self.selected = note
            .and_then(|note| {
                self.displayed_nodes(view)
                    .iter()
                    .position(|item| item.path == note.path)
            })
            .unwrap_or(0);
    }

    fn input(&mut self, key: KeyCode, workspace: &Workspace, view: &View<'_>, use_color: bool) {
        if let Some(preview) = &mut self.preview {
            match key {
                KeyCode::Esc => self.preview = None,
                KeyCode::Char('r') => {
                    preview.reader = !preview.reader;
                    preview.image = None;
                    preview.png = None;
                }
                KeyCode::Char('i') => {
                    let next = preview.image.map_or(0, |i| i + 1);
                    preview.png = None;
                    preview.image = None;
                    if let Some((_, dest)) = preview.hints.images.get(next) {
                        preview.image = Some(next);
                        if use_color && Kitty::detect().is_some() {
                            preview.png = preview::png(workspace, &preview.path, dest);
                        }
                    } else if next == 0 {
                        self.status = Some("No Markdown images in preview".into());
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    preview.offset =
                        (preview.offset + 1).min(preview.source.lines().count().saturating_sub(1));
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    preview.offset = preview.offset.saturating_sub(1)
                }
                _ => {}
            }
            return;
        }
        if let Some(offset) = &mut self.legend {
            match key {
                KeyCode::Esc | KeyCode::Char('?') => self.legend = None,
                KeyCode::Down | KeyCode::Char('j') => {
                    *offset = (*offset + 1).min(view.labels.len().saturating_sub(1));
                }
                KeyCode::Up | KeyCode::Char('k') => *offset = offset.saturating_sub(1),
                _ => {}
            }
            return;
        }
        let nodes = self.displayed_nodes(view);
        let node_count = nodes.len();
        let current = nodes.get(self.selected).copied();
        let matrix_target = self
            .matrix
            .as_ref()
            .and_then(|matrix| nodes.get(matrix.selection().1))
            .copied();
        if let Some(matrix) = &mut self.matrix {
            match key {
                KeyCode::Esc | KeyCode::Char('m') => self.matrix = None,
                KeyCode::Enter => {
                    if let Some(note) = matrix_target {
                        self.preview = Some(Preview::open(workspace, &note.path));
                    }
                }
                _ => {
                    matrix.input(key, node_count);
                    self.selected = matrix.selection().0;
                    self.link_offset = 0;
                }
            }
            return;
        }
        match key {
            KeyCode::Tab | KeyCode::Char('g') if key == KeyCode::Tab || self.graph => {
                if key == KeyCode::Tab {
                    self.graph = !self.graph;
                } else {
                    self.grouped = !self.grouped;
                }
                self.reselect(view, current);
            }
            KeyCode::Char('m') if self.graph => self.matrix = Some(Matrix::new(self.selected)),
            KeyCode::Char('?') if self.graph => self.legend = Some(0),
            KeyCode::Down | KeyCode::Char('j') => self.select(1, node_count),
            KeyCode::Up | KeyCode::Char('k') => self.select(-1, node_count),
            KeyCode::Left | KeyCode::Char('h') if self.graph => {
                self.link_offset = self.link_offset.saturating_sub(1);
            }
            KeyCode::Right | KeyCode::Char('l') if self.graph => {
                self.link_offset = (self.link_offset + 1)
                    .min(outgoing(&view.graph, current).len().saturating_sub(1));
            }
            KeyCode::Enter => {
                if let Some(note) = current {
                    self.preview = Some(Preview::open(workspace, &note.path));
                }
            }
            _ => {}
        }
    }

    fn select(&mut self, step: isize, count: usize) {
        self.selected = self
            .selected
            .saturating_add_signed(step)
            .min(count.saturating_sub(1));
        self.link_offset = 0;
    }

    fn draw(
        &self,
        output: &mut Stdout,
        view: &View<'_>,
        size: (u16, u16),
        colors: Option<&[Color; 6]>,
    ) -> io::Result<()> {
        let (width, height) = size;
        let nodes = self.displayed_nodes(view);
        let graph = &view.graph;
        queue!(output, Clear(ClearType::All))?;
        if width < 18 || height < 6 {
            row(output, width, 0, "Terminal too small", None)?;
            return output.flush();
        }

        if let Some(preview) = &self.preview {
            row(
                output,
                width,
                0,
                &format!(
                    "{}: {}",
                    if preview.reader { "Reader" } else { "Preview" },
                    preview.path
                ),
                None,
            )?;
            if let Some(i) = preview.image {
                let (line, dest) = &preview.hints.images[i];
                let label = if preview.png.is_some() {
                    "PNG"
                } else {
                    "text only"
                };
                row(
                    output,
                    width,
                    1,
                    &format!("{label} line {line}: {dest}"),
                    None,
                )?;
            } else {
                for (line, (index, text)) in
                    (1..height - 1).zip(preview.source.lines().enumerate().skip(preview.offset))
                {
                    if preview.reader {
                        let (formatted, color) = reader_line(text, preview.hints.rows[index]);
                        row(output, width, line, &formatted, colors.and(color))?;
                    } else {
                        row(output, width, line, text, None)?;
                    }
                }
            }
            row(
                output,
                width,
                height - 1,
                self.status.as_deref().unwrap_or(
                    "r reader/source  i images/text  j/k scroll  Esc back  o open  q quit",
                ),
                None,
            )?;
            return output.flush();
        }

        if let Some(offset) = self.legend {
            row(output, width, 0, "Label legend", None)?;
            for (line, (label, count)) in (1..height - 1).zip(view.labels.iter().skip(offset)) {
                let name = label.unwrap_or("(unlabeled)");
                let color = label.and_then(|label| label_color(label, colors));
                row(output, width, line, &format!("{name} ({count})"), color)?;
            }
            row(
                output,
                width,
                height - 1,
                self.status
                    .as_deref()
                    .unwrap_or("j/k scroll  Esc back  q quit"),
                None,
            )?;
            return output.flush();
        }
        if let Some(matrix) = &self.matrix {
            for (line, text) in (0..height - 1).zip(matrix.draw(graph, nodes, (width, height - 1)))
            {
                row(output, width, line, &text, None)?;
            }
            let footer = self
                .status
                .as_deref()
                .unwrap_or("Esc back  Enter preview  o note  O link  q quit");
            row(output, width, height - 1, footer, None)?;
            return output.flush();
        }
        let title = if self.graph {
            format!(
                "{}{} ({} notes, {} links)",
                view.title,
                if self.grouped { " by label" } else { "" },
                nodes.len(),
                graph.edges.len()
            )
        } else {
            format!("Documents ({})", nodes.len())
        };
        row(output, width, 0, &title, None)?;
        let visible_notes = if self.graph {
            (height - 3) / 2
        } else {
            height - 2
        };
        let first = self.selected.saturating_sub(usize::from(visible_notes - 1));
        if nodes.is_empty() {
            row(output, width, 1, "(no notes)", None)?;
        }
        for (index, note) in nodes
            .iter()
            .enumerate()
            .skip(first)
            .take(visible_notes.into())
        {
            let marker = if index == self.selected { '>' } else { ' ' };
            let mut text = format!("{marker} {}", note.path);
            let color = if self.graph {
                note.primary_label().and_then(|label| {
                    text.push_str(&format!(" [{label}]"));
                    label_color(label, colors)
                })
            } else {
                if !note.title.is_empty() {
                    text.push_str(&format!("  {}", note.title));
                }
                None
            };
            let line = (index - first + 1) as u16;
            row(output, width, line, &text, color)?;
        }

        let footer = if self.graph {
            let links = outgoing(graph, nodes.get(self.selected).copied());
            let heading = format!("Outgoing links ({})", links.len());
            row(output, width, visible_notes + 1, &heading, None)?;
            for (line, edge) in
                (visible_notes + 2..height - 1).zip(links.iter().skip(self.link_offset))
            {
                row(output, width, line, &format!("  -> {}", edge.to), None)?;
            }
            "Tab list  m matrix  ? legend  d local  f label  x reset  g group  Enter preview  o/O open"
        } else {
            "Tab graph  Enter preview  j/k notes  o open  q quit"
        };
        row(
            output,
            width,
            height - 1,
            self.status.as_deref().unwrap_or(footer),
            None,
        )?;
        output.flush()
    }
}

fn outgoing<'a, 'b>(graph: &'a Graph<'b>, note: Option<&Document>) -> &'a [Edge<'b>] {
    let Some(note) = note else {
        return &[];
    };
    let path = note.path.as_str();
    let start = graph.edges.partition_point(|edge| edge.from < path);
    let end = graph.edges.partition_point(|edge| edge.from <= path);
    &graph.edges[start..end]
}

fn label_color(label: &str, colors: Option<&[Color; 6]>) -> Option<Color> {
    let colors = colors?;
    let hash = label
        .bytes()
        .fold(0u64, |sum, byte| (sum * 31 + u64::from(byte)) % 2147483647);
    Some(colors[hash as usize % colors.len()])
}

fn row(
    output: &mut Stdout,
    width: u16,
    line: u16,
    text: &str,
    color: Option<Color>,
) -> io::Result<()> {
    queue!(output, MoveTo(0, line))?;
    if let Some(color) = color {
        queue!(output, SetForegroundColor(color))?;
    }
    queue!(output, Print(terminal_text(text, width)))?;
    if color.is_some() {
        queue!(output, ResetColor)?;
    }
    Ok(())
}

fn terminal_text(text: &str, width: u16) -> String {
    // Leave the last column free to avoid autowrap. Allow two columns for
    // each non-ASCII scalar; clipping can be conservative for combining text.
    let mut remaining = usize::from(width.saturating_sub(1));
    let mut clipped = String::new();
    for ch in text.chars() {
        if ch.is_control() {
            let escaped = ch.escape_default();
            if escaped.len() > remaining {
                break;
            }
            remaining -= escaped.len();
            clipped.extend(escaped);
        } else {
            let columns = if ch.is_ascii() { 1 } else { 2 };
            if columns > remaining {
                break;
            }
            remaining -= columns;
            clipped.push(ch);
        }
    }
    clipped
}

fn reader_line(text: &str, block: Block) -> (String, Option<Color>) {
    match block {
        Block::Heading => (
            format!("> {}", text.trim_start_matches('#').trim_start()),
            Some(Color::Cyan),
        ),
        Block::Metadata => (format!(". {text}"), Some(Color::DarkGrey)),
        Block::Table => (format!(": {text}"), Some(Color::Yellow)),
        Block::Code => (format!("| {text}"), Some(Color::Green)),
        Block::Math => {
            let math = text
                .strip_prefix('$')
                .and_then(|s| s.strip_suffix('$'))
                .unwrap_or(text);
            (format!("= {math}"), Some(Color::Magenta))
        }
        Block::Text => (text.into(), None),
    }
}
