use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding};

use super::{ColorDepth, Palette};

/// A palette resolved to terminal colors, plus the styling helpers grove uses
/// (panes, modals, key chips, hint rows).
#[derive(Debug, Clone)]
pub struct Theme {
    palette: &'static Palette,
    depth: ColorDepth,
    bg: Color,
    bg_raised: Color,
    sel: Color,
    border: Color,
    fg: Color,
    dim: Color,
    accent: Color,
    branch: Color,
    ok: Color,
    err: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::new(&Palette::DEFAULT, ColorDepth::default())
    }
}

impl Theme {
    pub fn new(palette: &'static Palette, depth: ColorDepth) -> Self {
        let c = |hex| depth.color(hex);
        Theme {
            palette,
            depth,
            bg: c(palette.bg()),
            bg_raised: c(palette.bg_raised()),
            sel: c(palette.sel()),
            border: c(palette.border()),
            fg: c(palette.fg()),
            dim: c(palette.dim()),
            accent: c(palette.accent()),
            branch: c(palette.branch()),
            ok: c(palette.ok()),
            err: c(palette.err()),
        }
    }

    /// The same color depth with another scheme.
    #[must_use]
    pub fn with_palette(&self, palette: &'static Palette) -> Self {
        Theme::new(palette, self.depth)
    }

    pub fn palette(&self) -> &'static Palette {
        self.palette
    }

    pub fn depth(&self) -> ColorDepth {
        self.depth
    }

    pub fn bg(&self) -> Color {
        self.bg
    }
    pub fn bg_raised(&self) -> Color {
        self.bg_raised
    }
    pub fn sel(&self) -> Color {
        self.sel
    }
    pub fn border(&self) -> Color {
        self.border
    }
    pub fn fg(&self) -> Color {
        self.fg
    }
    pub fn dim(&self) -> Color {
        self.dim
    }
    pub fn accent(&self) -> Color {
        self.accent
    }
    pub fn branch(&self) -> Color {
        self.branch
    }
    pub fn ok(&self) -> Color {
        self.ok
    }
    pub fn err(&self) -> Color {
        self.err
    }

    pub fn s(&self, fg: Color) -> Style {
        Style::new().fg(fg)
    }

    pub fn text(&self) -> Style {
        Style::new().fg(self.fg)
    }

    pub fn dimmed(&self) -> Style {
        Style::new().fg(self.dim)
    }

    pub fn bold(&self, fg: Color) -> Style {
        Style::new().fg(fg).add_modifier(Modifier::BOLD)
    }

    /// A titled pane: rounded border, title inset top-left, key hint inset
    /// top-right. Focus turns border and title to the accent color.
    pub fn pane<'a>(&self, title: impl Into<Line<'a>>, hint: &str, focused: bool) -> Block<'a> {
        let edge = if focused { self.accent } else { self.border };
        let title_color = if focused { self.accent } else { self.dim };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(edge))
            .title(padded(title.into()).style(Style::new().fg(title_color)))
            .padding(Padding::horizontal(1))
            .style(Style::new().bg(self.bg).fg(self.fg));
        self.with_hint(block, hint)
    }

    /// Popup/modal frame: raised background, border in `edge`.
    pub fn modal<'a>(&self, title: impl Into<Line<'a>>, hint: &str, edge: Color) -> Block<'a> {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(edge))
            .title(padded(title.into()))
            .padding(Padding::horizontal(1))
            .style(Style::new().bg(self.bg_raised).fg(self.fg));
        self.with_hint(block, hint)
    }

    fn with_hint<'a>(&self, block: Block<'a>, hint: &str) -> Block<'a> {
        if hint.is_empty() {
            block
        } else {
            block.title_top(Line::from(format!(" {hint} ")).style(self.dimmed()).right_aligned())
        }
    }

    /// Primary key chip: accent background, dark bold text.
    pub fn key<'a>(&self, label: impl Into<String>) -> Span<'a> {
        Span::styled(
            format!(" {} ", label.into()),
            Style::new().bg(self.accent).fg(self.bg).add_modifier(Modifier::BOLD),
        )
    }

    /// Red chip for destructive choices.
    pub fn key_red<'a>(&self, label: impl Into<String>) -> Span<'a> {
        Span::styled(
            format!(" {} ", label.into()),
            Style::new().bg(self.err).fg(self.bg).add_modifier(Modifier::BOLD),
        )
    }

    /// Secondary key chip used in hint rows.
    pub fn key_dim<'a>(&self, label: impl Into<String>) -> Span<'a> {
        Span::styled(format!(" {} ", label.into()), Style::new().bg(self.border).fg(self.fg))
    }

    /// `[j/k] move   [⏎] open …`
    pub fn hints<'a>(&self, items: &[(&str, &str)]) -> Line<'a> {
        let mut spans = Vec::new();
        for (i, (key, label)) in items.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw("  "));
            }
            spans.push(self.key_dim(key.to_string()));
            spans.push(Span::styled(format!(" {label}"), self.text()));
        }
        Line::from(spans)
    }

    /// A list row padded to `width`, on the selection background when selected.
    pub fn row<'a>(&self, mut spans: Vec<Span<'a>>, width: usize, selected: bool) -> Line<'a> {
        let used: usize = spans.iter().map(|s| s.width()).sum();
        if used < width {
            spans.push(Span::raw(" ".repeat(width - used)));
        }
        let line = Line::from(spans);
        if selected {
            line.style(Style::new().bg(self.sel))
        } else {
            line
        }
    }
}

fn padded(mut title: Line<'_>) -> Line<'_> {
    title.spans.insert(0, Span::raw(" "));
    title.spans.push(Span::raw(" "));
    title
}
