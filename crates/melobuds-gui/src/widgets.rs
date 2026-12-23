use std::f32::consts::{FRAC_PI_2, TAU};

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{column, container, row, stack, svg, text};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Theme};

use crate::theme::{self, Palette};

/// Smoothly interpolates battery color: 100% green -> 50% amber -> 0% red.
pub fn battery_color(pct: u8) -> Color {
    let t = (pct.min(100) as f32) / 100.0;
    let red = Color::from_rgb8(239, 68, 68);
    let amber = Color::from_rgb8(245, 158, 11);
    let green = Color::from_rgb8(34, 197, 94);
    if t >= 0.5 {
        lerp_color(amber, green, (t - 0.5) * 2.0)
    } else {
        lerp_color(red, amber, t * 2.0)
    }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// Builds a mathematically exact circular arc using `move_to`/`line_to` segments
/// to avoid tessellation kinks/bulges from `lyon` thick-stroked arcs.
fn exact_arc_path(center: Point, radius: f32, start: f32, end: f32) -> Path {
    let sweep = (end - start).abs();
    let steps = ((sweep / TAU) * 120.0).ceil().max(8.0) as usize;
    let mut builder = canvas::path::Builder::new();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start + (end - start) * t;
        let pt = Point::new(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        );
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    builder.build()
}

pub struct BatteryRing {
    pub percent: Option<u8>,
    pub track_color: Color,
    pub inner_fill: Color,
    pub muted_color: Color,
    pub stroke_width: f32,
    pub clockwise: bool,
    pub show_glow: bool,
}

impl<Message> canvas::Program<Message> for BatteryRing {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let glow_extra = if self.show_glow { 5.0 } else { 0.0 };
        let radius = (bounds.width.min(bounds.height) - (self.stroke_width + glow_extra)) / 2.0 - 2.0;

        // Soft inner disc behind the earbud artwork
        let disc = Path::circle(center, (radius - self.stroke_width * 0.7).max(1.0));
        frame.fill(&disc, self.inner_fill);

        // Background track ring (exact circle)
        let track = exact_arc_path(center, radius, 0.0, TAU);
        frame.stroke(
            &track,
            Stroke::default()
                .with_color(self.track_color)
                .with_width(self.stroke_width),
        );

        // Foreground progress arc from 12 o'clock (clockwise for right/case, mirrored for left)
        if let Some(pct) = self.percent {
            let color = battery_color(pct);
            let frac = (pct.min(100) as f32) / 100.0;
            if frac > 0.0 {
                let sweep = frac * TAU;
                let (start, end) = if self.clockwise {
                    (-FRAC_PI_2, -FRAC_PI_2 + sweep)
                } else {
                    (-FRAC_PI_2 - sweep, -FRAC_PI_2)
                };
                let arc_path = exact_arc_path(center, radius, start, end);

                if self.show_glow {
                    frame.stroke(
                        &arc_path,
                        Stroke {
                            style: Color { a: 0.22, ..color }.into(),
                            width: self.stroke_width + 5.0,
                            line_cap: canvas::LineCap::Round,
                            line_join: canvas::LineJoin::Round,
                            ..Stroke::default()
                        },
                    );
                }

                frame.stroke(
                    &arc_path,
                    Stroke {
                        style: color.into(),
                        width: self.stroke_width,
                        line_cap: canvas::LineCap::Round,
                        line_join: canvas::LineJoin::Round,
                        ..Stroke::default()
                    },
                );
            }
        } else {
            let ring = exact_arc_path(center, radius, 0.0, TAU);
            frame.stroke(
                &ring,
                Stroke::default()
                    .with_color(Color {
                        a: 0.16,
                        ..self.muted_color
                    })
                    .with_width(self.stroke_width),
            );
        }

        vec![frame.into_geometry()]
    }
}

/// Renders an earbud SVG centered inside a circular battery progress ring.
pub fn earbud_ring<'a, Message: 'a>(
    side_badge: &'static str,
    side_label: &'static str,
    percent: Option<u8>,
    handle: svg::Handle,
    clockwise: bool,
    show_glow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let ring_size = 132.0;
    let ring = Canvas::new(BatteryRing {
        percent,
        track_color: if show_glow {
            Color::from_rgba(1.0, 1.0, 1.0, 0.08)
        } else {
            Color::from_rgb8(226, 232, 240)
        },
        inner_fill: palette.surface_alt,
        muted_color: palette.text_muted,
        stroke_width: 7.0,
        clockwise,
        show_glow,
    })
    .width(Length::Fixed(ring_size))
    .height(Length::Fixed(ring_size));

    let bud = container(
        svg(handle)
            .width(Length::Fixed(82.0))
            .height(Length::Fixed(82.0)),
    )
    .center_x(Length::Fixed(ring_size))
    .center_y(Length::Fixed(ring_size));

    let badge_color = percent.map(battery_color).unwrap_or(palette.text_muted);
    let pct_text = percent.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());

    let graphic = container(stack![ring, bud])
        .width(Length::Fixed(ring_size))
        .height(Length::Fixed(ring_size));

    column![
        graphic,
        row![
            container(text(side_badge).size(11).color(badge_color))
                .padding([2, 7])
                .style(move |_| theme::status_pill_style(badge_color)),
            text(pct_text).size(17).color(if percent.is_some() {
                palette.text
            } else {
                palette.text_muted
            }),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(side_label).size(11).color(palette.text_muted),
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .into()
}

/// Compact circular case battery pill placed alongside or below the earbuds.
pub fn case_battery_pill<'a, Message: 'a>(
    percent: Option<u8>,
    show_glow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let color = percent.map(battery_color).unwrap_or(palette.text_muted);
    let size = 42.0;
    let mini_ring = Canvas::new(BatteryRing {
        percent,
        track_color: if show_glow {
            Color::from_rgba(1.0, 1.0, 1.0, 0.09)
        } else {
            Color::from_rgb8(226, 232, 240)
        },
        inner_fill: palette.card,
        muted_color: palette.text_muted,
        stroke_width: 3.5,
        clockwise: true,
        show_glow: false,
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size));

    let pct_text = percent.map(|v| format!("{v}%")).unwrap_or_else(|| "—".into());
    let dot = container(text(pct_text).size(10).color(color))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size));

    container(
        row![
            stack![mini_ring, dot],
            column![
                text("Charging Case").size(12).color(palette.text),
                text(if percent == Some(0) {
                    "Closed / Idle"
                } else if percent.is_some() {
                    "Battery level"
                } else {
                    "Waiting for buds"
                })
                .size(10)
                .color(palette.text_muted),
            ]
            .spacing(1),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([8, 14])
    .style(move |_| theme::subcard_style(palette))
    .into()
}

/// Smooth jumping-circle animation shown on the connecting screen.
pub struct JumpingCircle {
    pub phase: f32, // seconds elapsed
    pub color: Color,
    pub shadow_color: Color,
    pub animate: bool,
}

impl<Message> canvas::Program<Message> for JumpingCircle {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let floor_y = bounds.height - 20.0;
        let base_r = 20.0;

        // Parabolic bounce curve (0.0 at floor -> 1.0 at peak)
        let cycle = if self.animate {
            (self.phase * 1.6) % 1.0
        } else {
            0.0
        };
        let norm = 2.0 * cycle - 1.0; // -1..1
        let height = (1.0 - norm * norm).max(0.0); // smooth gravity parabola
        let jump_px = 46.0;
        let y = floor_y - base_r - height * jump_px;

        // Subtle squash right near the ground impact
        let impact = if self.animate && height < 0.12 {
            1.0 - height / 0.12
        } else {
            0.0
        };
        let rx = base_r * (1.0 + 0.16 * impact);
        let ry = base_r * (1.0 - 0.16 * impact);

        // Soft floor shadow shrinks and fades as the circle jumps higher
        let shadow_w = (base_r * (1.15 - 0.55 * height)).max(6.0);
        let shadow_alpha = if self.animate {
            0.22 * (1.0 - 0.65 * height)
        } else {
            0.16
        };
        let shadow_path = ellipse_path(Point::new(cx, floor_y + 2.0), shadow_w, 4.5);
        frame.fill(&shadow_path, Color { a: shadow_alpha, ..self.shadow_color });

        // Jumping circle with slight vertical squash on bounce
        let body = ellipse_path(Point::new(cx, y), rx, ry);
        frame.fill(&body, self.color);

        // Soft glossy highlight inside the circle
        let highlight = Path::circle(
            Point::new(cx - rx * 0.28, y - ry * 0.3),
            (ry * 0.22).max(2.0),
        );
        frame.fill(&highlight, Color::from_rgba(1.0, 1.0, 1.0, 0.35));

        vec![frame.into_geometry()]
    }
}

fn ellipse_path(center: Point, rx: f32, ry: f32) -> Path {
    let steps = 48usize;
    let mut builder = canvas::path::Builder::new();
    for i in 0..=steps {
        let angle = (i as f32 / steps as f32) * TAU;
        let pt = Point::new(center.x + rx * angle.cos(), center.y + ry * angle.sin());
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    builder.close();
    builder.build()
}

pub fn jumping_circle<'a, Message: 'a>(
    phase: f32,
    animate: bool,
    palette: Palette,
) -> Element<'a, Message> {
    Canvas::new(JumpingCircle {
        phase,
        color: if animate {
            palette.accent
        } else {
            palette.text_muted
        },
        shadow_color: Color::BLACK,
        animate,
    })
    .width(Length::Fixed(120.0))
    .height(Length::Fixed(104.0))
    .into()
}
