use std::io::{self, Stdout, Write};
use std::path::Path;

use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::{Color, Print, ResetColor, SetForegroundColor};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};
use igneous_core::graph::{Edge, Graph};
use igneous_core::index::Document;
use igneous_core::workspace::Workspace;

const PREVIEW_BYTES: u16 = 16 * 1024;
const LABEL_COLORS: [Color; 6] = [
    Color::Cyan,
    Color::Green,
    Color::Yellow,
    Color::Blue,
    Color::Magenta,
    Color::Red,
];

struct Screen {
    output: Stdout,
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
            #[cfg(windows)]
            console_modes,
        };
        execute!(screen.output, EnterAlternateScreen, Hide)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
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
    preview: Option<Preview>,
}

struct Preview {
    source: String,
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
        Self { source, offset: 0 }
    }
}

pub fn run(workspace: &Workspace, graph: Graph<'_>, no_color: bool) -> io::Result<()> {
    let use_color = !no_color && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    let mut dimensions = terminal::size()?;
    #[cfg(unix)]
    let mut interrupts = signal_hook::iterator::Signals::new([
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
    ])?;
    let mut screen = Screen::enter()?;
    let mut browser = Browser::default();
    let grouped: Vec<_> = graph.groups().into_values().flatten().collect();
    loop {
        let nodes = browser.displayed_nodes(&graph, &grouped);
        browser.draw(&mut screen.output, &graph, nodes, dimensions, use_color)?;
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
                    browser.input(key.code, workspace, &graph, &grouped);
                    break;
                }
                _ => {}
            }
        }
    }
}

impl Browser {
    fn displayed_nodes<'a, 'b>(
        &self,
        graph: &'a Graph<'b>,
        grouped: &'a [&'b Document],
    ) -> &'a [&'b Document] {
        if self.graph && self.grouped {
            grouped
        } else {
            &graph.nodes
        }
    }

    fn input(
        &mut self,
        key: KeyCode,
        workspace: &Workspace,
        graph: &Graph<'_>,
        grouped: &[&Document],
    ) {
        if let Some(preview) = &mut self.preview {
            match key {
                KeyCode::Esc => self.preview = None,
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
        let nodes = self.displayed_nodes(graph, grouped);
        let current = nodes.get(self.selected).copied();
        match key {
            KeyCode::Tab | KeyCode::Char('g') if key == KeyCode::Tab || self.graph => {
                if key == KeyCode::Tab {
                    self.graph = !self.graph;
                } else {
                    self.grouped = !self.grouped;
                }
                if let Some(note) = current {
                    let ordered = self.displayed_nodes(graph, grouped);
                    self.selected = ordered
                        .iter()
                        .position(|item| item.path == note.path)
                        .unwrap_or(0);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => self.select(1, nodes.len()),
            KeyCode::Up | KeyCode::Char('k') => self.select(-1, nodes.len()),
            KeyCode::Left | KeyCode::Char('h') if self.graph => {
                self.link_offset = self.link_offset.saturating_sub(1);
            }
            KeyCode::Right | KeyCode::Char('l') if self.graph => {
                self.link_offset =
                    (self.link_offset + 1).min(outgoing(graph, current).len().saturating_sub(1));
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
        graph: &Graph<'_>,
        nodes: &[&Document],
        size: (u16, u16),
        use_color: bool,
    ) -> io::Result<()> {
        let (width, height) = size;
        queue!(output, Clear(ClearType::All))?;
        if width < 18 || height < 6 {
            row(output, width, 0, "Terminal too small", None)?;
            return output.flush();
        }

        if let Some(preview) = &self.preview {
            let path = &nodes[self.selected].path;
            row(output, width, 0, &format!("Preview: {path}"), None)?;
            for (line, text) in (1..height - 1).zip(preview.source.lines().skip(preview.offset)) {
                row(output, width, line, text, None)?;
            }
            row(
                output,
                width,
                height - 1,
                "j/k scroll  Esc back  q quit",
                None,
            )?;
            return output.flush();
        }

        let title = if self.graph {
            format!(
                "{} ({} notes, {} links)",
                if self.grouped {
                    "Graph by label"
                } else {
                    "Graph"
                },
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
                note.primary_label().map(|label| {
                    text.push_str(&format!(" [{label}]"));
                    label_color(label)
                })
            } else {
                if !note.title.is_empty() {
                    text.push_str(&format!("  {}", note.title));
                }
                None
            };
            let line = (index - first + 1) as u16;
            row(output, width, line, &text, color.filter(|_| use_color))?;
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
            "Tab list  g group  Enter preview  j/k notes  h/l links  q quit"
        } else {
            "Tab graph  Enter preview  j/k notes  q quit"
        };
        row(output, width, height - 1, footer, None)?;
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

fn label_color(label: &str) -> Color {
    let hash = label
        .bytes()
        .fold(0u64, |sum, byte| (sum * 31 + u64::from(byte)) % 2147483647);
    LABEL_COLORS[hash as usize % LABEL_COLORS.len()]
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
