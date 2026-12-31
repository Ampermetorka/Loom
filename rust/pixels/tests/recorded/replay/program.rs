use super::Log;

impl Log<'_> {
    fn copy(&mut self, out: &mut Vec<f64>, count: usize) {
        let (values, rest) = self.0.split_at(count);
        out.extend_from_slice(values);
        self.0 = rest;
    }

    fn count(&mut self, out: &mut Vec<f64>) -> usize {
        let value = self.number();
        out.push(value);
        value as usize
    }

    fn rect(&mut self) -> [f64; 4] {
        let [x, y, _, _, _, _, width, height] = self.take();
        [x, y, width, height]
    }

    fn shape(&mut self, out: &mut Vec<f64>) {
        self.copy(out, 12);
        match self.count(out) {
            kind @ 0..=2 => {
                if kind == 2 {
                    out.push(self.number());
                }
                out.extend(self.rect());
                self.take::<4>();
            }
            3 => {
                out.push(self.number());
                for _ in 0..self.count(out) {
                    let coordinates = match self.count(out) {
                        0 | 1 => 2,
                        2 => 6,
                        3 => 0,
                        _ => panic!("path element"),
                    };
                    self.copy(out, coordinates);
                }
            }
            _ => panic!("shape"),
        }
    }

    fn image(&mut self, out: &mut Vec<f64>) {
        self.copy(out, 12);
        out.extend(self.rect());
        self.copy(out, 5);
        self.take::<4>();
        out.push(self.number());
    }

    fn ellipse(&mut self) -> [f64; 4] {
        assert_eq!(self.number(), 1.0);
        let rect = self.rect();
        self.take::<4>();
        rect
    }

    fn stroke(&mut self, out: &mut Vec<f64>) {
        let color = self.take::<4>();
        let hollow = self.flag();
        out.push(if hollow { 2.0 } else { 1.0 });
        out.extend(color);
        self.copy(out, 12);
        let outer = self.ellipse();
        if hollow {
            let [x, y, w, h] = outer;
            let inner = self.ellipse();
            let width = (w - inner[2]) / 2.0;
            out.extend([x + width / 2.0, y + width / 2.0, w - width, h - width, width]);
        } else {
            out.push(1.0);
            out.extend(outer);
        }
    }

    pub fn shapes(mut self) -> Vec<f64> {
        let mut out = Vec::new();
        while !self.0.is_empty() {
            self.shape(&mut out);
        }
        out
    }

    pub fn picture(mut self) -> Vec<f64> {
        let mut out = Vec::new();
        while !self.0.is_empty() {
            if self.count(&mut out) == 1 {
                for _ in 0..self.count(&mut out) {
                    if self.count(&mut out) == 1 {
                        self.image(&mut out);
                    } else {
                        self.shape(&mut out);
                    }
                }
                continue;
            }
            self.copy(&mut out, 2);
            let kind = self.number();
            if kind == 2.0 {
                self.stroke(&mut out);
                continue;
            }
            out.push(kind);
            match kind as usize {
                0 => self.shape(&mut out),
                1 => {
                    self.copy(&mut out, 4);
                    self.shape(&mut out);
                }
                3 => self.image(&mut out),
                4 => {
                    self.copy(&mut out, 16);
                    let colors = self.count(&mut out);
                    self.copy(&mut out, 4 * colors);
                    let locations = self.count(&mut out);
                    self.copy(&mut out, locations);
                }
                _ => panic!("picture step"),
            }
        }
        out
    }
}
