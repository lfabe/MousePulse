use super::canvas::{Canvas, Color};
use crate::layout::{Control, Icon};
use std::f32::consts::TAU;

impl Canvas {
    pub fn menu_icon(&self, control: &Control, x: f32, y: f32, c: Color) {
        match control {
            Control::Mouse(_) => {
                self.outline([x - 6., y - 9., 12., 18.], 6., 1.6, c);
                self.line(x, y - 8., x, y - 3., 1.6, c);
            }
            Control::Settings => self.gear(x, y, c),
            Control::Pause(true) => self.strip(
                &[
                    (x - 5., y - 7.),
                    (x + 6., y),
                    (x - 5., y + 7.),
                    (x - 5., y - 7.),
                ],
                1.7,
                c,
            ),
            Control::Pause(false) => {
                for a in [x - 4., x + 4.] {
                    self.fill([a - 1.6, y - 7., 3.2, 14.], 1., c)
                }
            }
            Control::Quit => {
                self.arc((x, y + 1.), 7., -55., 290., 1.7, c);
                self.line(x, y - 8., x, y, 1.7, c);
            }
            _ => {}
        }
    }
    pub fn logo(&self, x: f32, y: f32) {
        self.outline([x - 8.5, y - 12.5, 17., 25.], 8.5, 2.2, self.p.accent);
        self.line(x, y - 12., x, y - 2., 2.2, self.p.accent);
    }

    pub fn gear(&self, x: f32, y: f32, c: Color) {
        let mut points = Vec::with_capacity(41);
        for i in 0..8 {
            for (f, r) in [
                (-0.30, 7.8),
                (-0.21, 9.9),
                (0.21, 9.9),
                (0.30, 7.8),
                (0.5, 7.6),
            ] {
                let angle = (i as f32 + f) * TAU / 8.;
                points.push((x + r * angle.cos(), y + r * angle.sin()));
            }
        }
        points.push(points[0]);
        self.strip(&points, 1.5, c);
        self.arc((x, y), 2.9, 0., 360., 1.45, c);
    }

    pub fn metric(&self, x: f32, y: f32, icon: Icon) {
        let c = self.p.sub;
        let line = |a: f32, b: f32, u: f32, v: f32| self.line(x + a, y + b, x + u, y + v, 1.55, c);
        match icon {
            Icon::Calendar => {
                self.outline([x - 8., y - 6., 16., 14.5], 1.7, 1.45, c);
                line(-7.5, -2., 7.5, -2.);
                line(-4., -8., -4., -4.5);
                line(4., -8., 4., -4.5);
            }
            Icon::Hourglass => {
                line(-6., -8., 6., -8.);
                line(-6., 8., 6., 8.);
                for s in [-1., 1.] {
                    self.strip(
                        &[
                            (x + s * 5., y - 7.5),
                            (x + s * 4.5, y - 3.5),
                            (x + s * 1.5, y - 0.6),
                            (x + s * 1.5, y + 0.6),
                            (x + s * 4.5, y + 3.5),
                            (x + s * 5., y + 7.5),
                        ],
                        1.55,
                        c,
                    );
                }
            }
            Icon::Clock | Icon::History => {
                let history = icon == Icon::History;
                self.arc(
                    (x + 0.5, y),
                    8.,
                    if history { 193. } else { 0. },
                    if history { 322. } else { 360. },
                    1.5,
                    c,
                );
                if history {
                    line(-8.5, -5., -8., -1.);
                    line(-8., -1., -4., -2.);
                }
                line(0.5, -4., 0.5, 0.);
                line(0.5, 0., 3.5, 2.);
            }
            Icon::Timer => {
                self.arc((x, y + 1.), 7.8, 0., 360., 1.55, c);
                line(-2., -9., 2., -9.);
                line(0., -9., 0., -6.5);
                line(5.5, -4.5, 7., -6.);
                line(0., 1., 0., -3.);
            }
            Icon::Click => {
                self.strip(
                    &[
                        (x - 2.5, y - 1.5),
                        (x + 9., y + 5.),
                        (x + 3., y + 6.5),
                        (x + 0.5, y + 11.),
                        (x - 2.5, y - 1.5),
                    ],
                    1.55,
                    c,
                );
                line(3., 6.5, 7., 11.5);
                for i in 0..4 {
                    let theta = TAU * (i + 4) as f32 / 8.;
                    let (dx, dy) = (theta.cos(), theta.sin());
                    line(dx * 4. - 2.5, dy * 4. - 1.5, dx * 7. - 2.5, dy * 7. - 1.5);
                }
            }
            Icon::Battery => {
                self.outline([x - 9., y - 5., 15., 10.], 2., 1.5, c);
                self.fill([x - 6.5, y - 2.5, 8., 5.], 1., c);
                line(8., -1.5, 8., 1.5);
            }
            Icon::Scroll => {
                self.outline([x - 4., y - 8., 8., 16.], 4., 1.5, c);
                for dy in [-3., 0., 3.] {
                    line(-1.5, dy, 1.5, dy)
                }
            }
            Icon::Distance => {
                line(-8., 0., 8., 0.);
                for s in [-1., 1.] {
                    line(s * 8., 0., s * 4., -4.);
                    line(s * 8., 0., s * 4., 4.);
                }
            }
            Icon::Device => {
                self.outline([x - 6., y - 8., 12., 16.], 6., 1.5, c);
                line(0., -8., 0., -2.);
            }
        }
    }

    pub fn neutral(&self) {
        let p = self.p;
        for i in 0..10 {
            let d = i as f32;
            self.oval([38. - d, 82. - d, 68. + d * 2., 91. + d * 2.], 0x030812, 5);
        }
        self.gradient([38., 68., 73., 103.], 36., p.track, p.field);
        self.outline([38., 68., 73., 103.], 36., 1., p.border);
        self.line(74.5, 68., 74.5, 103., 1.6, p.shade);
        self.fill([69.5, 81., 10., 23.], 5., p.bg);
        self.fill([72., 84., 5., 15.], 2.5, p.sub);
        self.dot(74.5, 115., 2., p.accent);
    }

    pub fn theme_icon(&self, i: usize, x: f32, y: f32, color: Color, bg: Color) {
        match i {
            0 => {
                self.arc((x, y), 8., 17., 254., 1.5, color);
                self.arc((x + 6., y - 5.), 7., 79., 125., 1.5, color);
            }
            1 => {
                self.arc((x, y), 5., 0., 360., 1.5, color);
                for j in 0..8 {
                    let (dy, dx) = (TAU * j as f32 / 8.).sin_cos();
                    self.line(
                        x + 8. * dx,
                        y + 8. * dy,
                        x + 10. * dx,
                        y + 10. * dy,
                        1.5,
                        color,
                    );
                }
            }
            _ => {
                self.dot(x, y, 9., color);
                self.fill([x - 9., y - 9., 9., 18.], 0., bg);
                self.arc((x, y), 8.8, 0., 360., 1.5, color);
            }
        }
    }
}
