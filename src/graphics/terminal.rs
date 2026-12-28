use std::io::{self, Write};

use crossterm::{
    cursor::{Hide, Show},
    event::{
        DisableMouseCapture, EnableMouseCapture, KeyboardEnhancementFlags,
        PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
    },
    execute, queue,
    style::ResetColor,
    terminal::{
        BeginSynchronizedUpdate, DisableLineWrap, EnableLineWrap, EndSynchronizedUpdate,
        EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
    },
};

use super::{Frame, frame::Label};

/// Mantiene la sesión de terminal hasta que el cliente sale o propaga un error.
pub struct Terminal {
    diff: Diff,
}

impl Terminal {
    pub fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        // Crear el guardián antes del primer cambio de pantalla para cubrir
        // también los errores de escritura durante la inicialización.
        let terminal = Self {
            diff: Diff::default(),
        };
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            Hide,
            DisableLineWrap,
            ResetColor,
            EnableMouseCapture,
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                    | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS
                    | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES,
            )
        )?;
        Ok(terminal)
    }

    pub fn draw(&mut self, frame: &Frame) -> io::Result<()> {
        let bytes = self.diff.encode(frame)?;
        if !bytes.is_empty() {
            let mut out = io::stdout().lock();
            out.write_all(bytes)?;
            out.flush()?;
        }
        Ok(())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            EndSynchronizedUpdate,
            PopKeyboardEnhancementFlags,
            DisableMouseCapture,
            ResetColor,
            EnableLineWrap,
            Show,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}

#[derive(Default)]
struct Diff {
    dimensions: (usize, usize),
    cells: Vec<Label>,
    bytes: Vec<u8>,
}

impl Diff {
    /// La caché guarda el resultado compuesto. Cambiar el fondo detrás de una
    /// etiqueta no invalida toda la fila ni el resto del fotograma.
    fn encode(&mut self, frame: &Frame) -> io::Result<&[u8]> {
        self.bytes.clear();
        let dimensions = (frame.width, frame.rows);
        let full = self.dimensions != dimensions;
        if full {
            self.cells.resize(frame.labels.len(), Label::default());
            self.dimensions = dimensions;
        }
        let mut fg = None;
        let mut bg = None;
        for row in 0..frame.rows {
            let mut adjacent = false;
            for x in 0..frame.width {
                let i = row * frame.width + x;
                let top = row * 2 * frame.width + x;
                let cell = frame.labels[i].unwrap_or_else(|| Label {
                    glyph: '▀',
                    fg: frame.pixels[top],
                    bg: frame.pixels[top + frame.width],
                });
                if !full && self.cells[i] == cell {
                    adjacent = false;
                    continue;
                }
                if self.bytes.is_empty() {
                    queue!(self.bytes, BeginSynchronizedUpdate)?;
                }
                if !adjacent {
                    write!(self.bytes, "\x1b[{};{}H", row + 1, x + 1)?;
                }
                if fg != Some(cell.fg) {
                    let [r, g, b] = cell.fg;
                    write!(self.bytes, "\x1b[38;2;{r};{g};{b}m")?;
                    fg = Some(cell.fg);
                }
                if bg != Some(cell.bg) {
                    let [r, g, b] = cell.bg;
                    write!(self.bytes, "\x1b[48;2;{r};{g};{b}m")?;
                    bg = Some(cell.bg);
                }
                write!(self.bytes, "{}", cell.glyph)?;
                adjacent = true;
                self.cells[i] = cell;
            }
        }
        if !self.bytes.is_empty() {
            queue!(self.bytes, EndSynchronizedUpdate)?;
        }
        Ok(&self.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_half_blocks_and_only_dirty_cells() {
        let mut diff = Diff::default();
        let mut frame = Frame::new(4, 2);
        frame.pixel(1, 2, [10, 20, 30]);
        frame.pixel(1, 3, [90, 89, 88]);
        let encoded = str::from_utf8(diff.encode(&frame).unwrap()).unwrap();
        assert!(encoded.contains("\x1b[38;2;10;20;30m\x1b[48;2;90;89;88m▀"));
        assert!(diff.encode(&frame).unwrap().is_empty());
        frame.text(1, 1, "á", [1; 3], [2; 3]);
        let encoded = str::from_utf8(diff.encode(&frame).unwrap()).unwrap();
        assert!(encoded.contains("\x1b[2;2H"));
        assert!(encoded.contains('á') && !encoded.contains('▀'));
        frame.clear([0; 3]);
        let encoded = str::from_utf8(diff.encode(&frame).unwrap()).unwrap();
        assert_eq!(encoded.matches('▀').count(), 1);
        let resized = Frame::new(8, 1);
        let encoded = str::from_utf8(diff.encode(&resized).unwrap()).unwrap();
        assert_eq!(encoded.matches('▀').count(), 8);
    }
}
