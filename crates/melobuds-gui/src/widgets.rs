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
