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

pub struct BatteryRing {
    pub percent: Option<u8>,
    pub track_color: Color,
    pub inner_fill: Color,
    pub muted_color: Color,
    pub stroke_width: f32,
    pub clockwise: bool,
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
        // Leave room for the outer glow halo so the ring never clips at canvas edges.
        let glow_extra = 5.0;
        let radius = (bounds.width.min(bounds.height) - (self.stroke_width + glow_extra)) / 2.0 - 1.5;

        // Soft inner disc behind the earbud artwork
        let disc = Path::circle(center, (radius - self.stroke_width * 0.65).max(1.0));
        frame.fill(&disc, self.inner_fill);

        // Background track ring
        let track = Path::circle(center, radius);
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
                // Subtle outer halo glow
                let mut glow_builder = canvas::path::Builder::new();
                glow_builder.arc(canvas::path::Arc {
                    center,
                    radius,
                    start_angle: start.into(),
                    end_angle: end.into(),
                });
                let glow_path = glow_builder.build();
                frame.stroke(
                    &glow_path,
                    Stroke {
                        style: Color { a: 0.22, ..color }.into(),
                        width: self.stroke_width + 5.0,
                        line_cap: canvas::LineCap::Round,
                        ..Stroke::default()
                    },
                );

                // Crisp main arc
                let mut arc_builder = canvas::path::Builder::new();
                arc_builder.arc(canvas::path::Arc {
                    center,
                    radius,
                    start_angle: start.into(),
                    end_angle: end.into(),
                });
                let arc_path = arc_builder.build();
                frame.stroke(
                    &arc_path,
                    Stroke {
                        style: color.into(),
                        width: self.stroke_width,
                        line_cap: canvas::LineCap::Round,
                        ..Stroke::default()
                    },
                );
            }
        } else {
            // Dashed-feel muted arc indicator when disconnected
            let ring = Path::circle(center, radius);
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
    palette: Palette,
) -> Element<'a, Message> {
    let ring_size = 132.0;
    let ring = Canvas::new(BatteryRing {
        percent,
        track_color: palette.card_border,
        inner_fill: palette.surface_alt,
        muted_color: palette.text_muted,
        stroke_width: 7.0,
        clockwise,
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
    palette: Palette,
) -> Element<'a, Message> {
    let color = percent.map(battery_color).unwrap_or(palette.text_muted);
    let size = 42.0;
    let mini_ring = Canvas::new(BatteryRing {
        percent,
        track_color: palette.card_border,
        inner_fill: palette.card,
        muted_color: palette.text_muted,
        stroke_width: 3.5,
        clockwise: true,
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
