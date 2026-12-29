//! Text on the framebuffer. Everything printed also goes to the serial port.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use aether_gfx::font::{draw_text, measure_text, FontStyle};
use aether_gfx::{Canvas, Color, PixelFormat};
use aether_kernel::boot_info::FramebufferInfo;
use aether_kernel::serial_print;

const FONT: FontStyle = FontStyle::Mono14;
const MARGIN: usize = 8;
const BACK: Color = Color::rgb(12, 13, 18);
const TEXT: Color = Color::rgb(222, 226, 234);

pub struct Console {
    fb: *mut u32,
    stride: usize,
    width: usize,
    height: usize,
    format: PixelFormat,
    cell_w: usize,
    cell_h: usize,
    cols: usize,
    rows: usize,
    text: Vec<char>,
    x: usize,
    y: usize,
    /// One character, drawn here first: the video memory is slow to read.
    cell: Canvas,
    lit: bool,
}

impl Console {
    pub fn new(fb: &FramebufferInfo) -> Self {
        let (w, h) = measure_text("M", FONT);
        let (cell_w, cell_h) = (w.max(1) as usize, h.max(1) as usize);
        let cols = (fb.width.saturating_sub(MARGIN * 2) / cell_w).max(1);
        let rows = (fb.height.saturating_sub(MARGIN * 2) / cell_h).max(1);
        let mut c = Self {
            fb: fb.base as *mut u32,
            stride: fb.stride,
            width: fb.width,
            height: fb.height,
            format: fb.pixel_format,
            cell_w,
            cell_h,
            cols,
            rows,
            text: vec![' '; cols * rows],
            x: 0,
            y: 0,
            cell: Canvas::new(cell_w, cell_h, fb.pixel_format),
            lit: false,
        };
        c.clear();
        c
    }

    /// Whether the whole grid is inside the screen (a tiny or missing one is left alone).
    fn visible(&self) -> bool {
        !self.fb.is_null()
            && MARGIN * 2 + self.cols * self.cell_w <= self.width
            && MARGIN * 2 + self.rows * self.cell_h <= self.height
    }

    pub fn clear(&mut self) {
        self.text.fill(' ');
        (self.x, self.y, self.lit) = (0, 0, false);
        if self.visible() {
            let p = BACK.to_pixel(self.format);
            for y in 0..self.height {
                for x in 0..self.width {
                    unsafe { self.fb.add(y * self.stride + x).write_volatile(p) };
                }
            }
        }
    }

    fn draw(&mut self, x: usize, y: usize, inverted: bool) {
        if !self.visible() {
            return;
        }
        let (back, ink) = if inverted { (TEXT, BACK) } else { (BACK, TEXT) };
        self.cell.clear(back);
        let c = self.text[y * self.cols + x];
        if c != ' ' {
            draw_text(&mut self.cell, 0, 0, c.encode_utf8(&mut [0; 4]), FONT, ink);
        }
        let (px, py) = (MARGIN + x * self.cell_w, MARGIN + y * self.cell_h);
        for row in 0..self.cell_h {
            for col in 0..self.cell_w {
                let v = self.cell.pixels[row * self.cell_w + col];
                unsafe { self.fb.add((py + row) * self.stride + px + col).write_volatile(v) };
            }
        }
    }

    pub fn cursor(&mut self, on: bool) {
        if on != self.lit {
            self.lit = on;
            self.draw(self.x, self.y, on);
        }
    }

    fn new_line(&mut self) {
        self.x = 0;
        if self.y + 1 < self.rows {
            self.y += 1;
            return;
        }
        // Only what changes is drawn again.
        let old = self.text.clone();
        self.text.copy_within(self.cols.., 0);
        let last = self.text.len() - self.cols;
        self.text[last..].fill(' ');
        for i in 0..self.text.len() {
            if self.text[i] != old[i] {
                self.draw(i % self.cols, i / self.cols, false);
            }
        }
    }

    /// Only on the screen.
    pub fn put(&mut self, c: char) {
        self.cursor(false);
        match c {
            '\n' => self.new_line(),
            '\r' => self.x = 0,
            '\t' => {
                for _ in 0..4 - self.x % 4 {
                    self.put(' ');
                }
            }
            _ => {
                let c = if c.is_control() { '.' } else { c };
                self.text[self.y * self.cols + self.x] = c;
                self.draw(self.x, self.y, false);
                // The cursor always stays on a cell of the grid.
                if self.x + 1 < self.cols {
                    self.x += 1;
                } else {
                    self.new_line();
                }
            }
        }
    }

    pub fn backspace(&mut self) {
        self.cursor(false);
        if self.x > 0 {
            self.x -= 1;
        } else if self.y > 0 {
            self.y -= 1;
            self.x = self.cols - 1;
        } else {
            return;
        }
        self.text[self.y * self.cols + self.x] = ' ';
        self.draw(self.x, self.y, false);
    }

    pub fn print(&mut self, s: &str) {
        serial_print!("{}", s);
        for c in s.chars() {
            self.put(c);
        }
    }
}

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.print(s);
        Ok(())
    }
}
