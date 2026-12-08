use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Mesh, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, TextStyle, Ui, Vec2,
};

// 1986 Miami Art Deco / Classic Vice City Palette — warm matte surfaces, zero sci-fi neon
pub const BG_CANVAS: Color32 = Color32::from_rgb(0x14, 0x10, 0x19);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(0x10, 0x0C, 0x15);
pub const BG_CARD: Color32 = Color32::from_rgb(0x1C, 0x16, 0x24);
pub const BG_CARD_INNER: Color32 = Color32::from_rgb(0x24, 0x1D, 0x2E);
pub const BG_TWILIGHT: Color32 = Color32::from_rgb(0x22, 0x18, 0x2C);
pub const BG_HOVER: Color32 = Color32::from_rgb(0x2D, 0x24, 0x3A);
pub const BG_TERMINAL: Color32 = Color32::from_rgb(0x0D, 0x0A, 0x12);
pub const BORDER: Color32 = Color32::from_rgb(0x34, 0x29, 0x40);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x28, 0x20, 0x33);

// Authentic 1980s Vice City Accents
pub const ACCENT_PINK: Color32 = Color32::from_rgb(0xE0, 0x5A, 0x8A); // Vice Flamingo Pink
pub const ACCENT_CORAL: Color32 = Color32::from_rgb(0xDC, 0x6E, 0x56); // Art Deco Coral
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(0xE4, 0x9A, 0x48); // Miami Mango-Gold
pub const ACCENT_MAGENTA: Color32 = Color32::from_rgb(0x9B, 0x4A, 0x86); // Vintage Orchid
pub const ACCENT_CYAN: Color32 = Color32::from_rgb(0x38, 0xA6, 0xA6); // Vintage Ocean-Teal

// Warm Editorial Typography
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xEF, 0xE6); // Warm Ivory Cream
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xB5, 0xA8, 0xBC); // Warm Sand-Stone
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x7F, 0x72, 0x89); // Muted Plum-Stone

// Grounded Status Tones
pub const STATUS_OK: Color32 = Color32::from_rgb(0x42, 0xA8, 0x7A);
pub const STATUS_WARN: Color32 = Color32::from_rgb(0xE4, 0x9A, 0x48);
pub const STATUS_ERR: Color32 = Color32::from_rgb(0xD1, 0x4D, 0x62);

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
    ]
    .into();

    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.indent = 16.0;
    style.spacing.slider_width = 210.0;
    style.spacing.combo_width = 185.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.scroll.handle_min_length = 28.0;
    style.spacing.scroll.floating = false;
    style.interaction.tooltip_delay = 0.25;

    let mut visuals = egui::Visuals::dark();
    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CARD;
    visuals.faint_bg_color = BG_CARD_INNER;
    visuals.extreme_bg_color = BG_TERMINAL;
    visuals.code_bg_color = BG_TERMINAL;
    visuals.hyperlink_color = ACCENT_CYAN;
    visuals.warn_fg_color = STATUS_WARN;
    visuals.error_fg_color = STATUS_ERR;

    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.menu_corner_radius = CornerRadius::same(3);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0x09, 0x06, 0x0E, 185),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0x09, 0x06, 0x0E, 170),
    };

    visuals.selection.bg_fill = with_alpha(ACCENT_PINK, 75);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PINK);
    visuals.text_cursor.stroke = Stroke::new(2.0_f32, ACCENT_AMBER);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.weak_bg_fill = BG_CARD_INNER;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(3);

    visuals.widgets.inactive.bg_fill = BG_CARD_INNER;
    visuals.widgets.inactive.weak_bg_fill = BG_CARD_INNER;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, with_alpha(ACCENT_PINK, 185));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

    visuals.widgets.active.bg_fill = lerp_color(BG_CARD_INNER, ACCENT_PINK, 0.24);
    visuals.widgets.active.weak_bg_fill = lerp_color(BG_CARD_INNER, ACCENT_PINK, 0.20);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PINK);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT_AMBER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(3);

    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(16, 14))
}

pub fn inner_card_frame() -> Frame {
    Frame::new()
        .fill(BG_CARD_INNER)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(12, 10))
}

pub fn callout_frame(accent: Color32) -> Frame {
    Frame::new()
        .fill(lerp_color(BG_CARD_INNER, accent, 0.12))
        .stroke(Stroke::new(1.0_f32, with_alpha(accent, 145)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(12, 9))
}

/// Crisp 1980s Miami Art Deco 3-band sunset graphic stripe:
/// Flamingo Pink -> Mango Gold -> Vintage Ocean Teal.
pub fn paint_sunset_ribbon(painter: &Painter, rect: Rect) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let w = rect.width();
    let x0 = rect.left();
    let x1 = x0 + w * 0.38;
    let x2 = x0 + w * 0.72;
    let x3 = rect.right();

    let bands = [
        (x0, x1, ACCENT_PINK),
        (x1, x2, ACCENT_AMBER),
        (x2, x3, ACCENT_CYAN),
    ];
    for (left, right, color) in bands {
        if right > left {
            let band_rect =
                Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(right, rect.bottom()));
            painter.rect_filled(band_rect, CornerRadius::ZERO, color);
        }
    }
}

/// Thin Art Deco horizontal divider rule with a short warm flamingo-to-gold editorial accent cap.
#[allow(dead_code)]
pub fn paint_deco_rule(painter: &Painter, rect: Rect) {
    if rect.width() <= 0.0 {
        return;
    }
    let y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, BORDER),
    );
    if rect.width() >= 48.0 {
        let cap_w = (rect.width() * 0.14).clamp(18.0, 44.0);
        let mid = rect.left() + cap_w * 0.55;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(mid, y)],
            Stroke::new(1.5_f32, ACCENT_PINK),
        );
        painter.line_segment(
            [Pos2::new(mid, y), Pos2::new(rect.left() + cap_w, y)],
            Stroke::new(1.5_f32, ACCENT_AMBER),
        );
    }
}

/// Paints a smooth horizontal two-color gradient clipped to a rounded rectangle.
pub fn paint_rounded_gradient(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    left_color: Color32,
    right_color: Color32,
) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5).max(0.0);
    if r <= 0.5 {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(rect.left_top(), left_color);
        mesh.colored_vertex(rect.right_top(), right_color);
        mesh.colored_vertex(rect.right_bottom(), right_color);
        mesh.colored_vertex(rect.left_bottom(), left_color);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
        return;
    }

    let segs_per_corner: usize = 6;
    let mut perimeter: Vec<Pos2> = Vec::with_capacity(segs_per_corner * 4 + 4);

    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -std::f32::consts::FRAC_PI_2, 0.0),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0, std::f32::consts::FRAC_PI_2),
        (
            Pos2::new(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
            std::f32::consts::PI * 1.5,
        ),
    ];

    for (center, start_a, end_a) in corners {
        for i in 0..=segs_per_corner {
            let frac = i as f32 / segs_per_corner as f32;
            let angle = start_a + (end_a - start_a) * frac;
            perimeter.push(Pos2::new(center.x + r * angle.cos(), center.y + r * angle.sin()));
        }
    }

    let center = rect.center();
    let center_t = ((center.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, lerp_color(left_color, right_color, center_t));

    for &pt in &perimeter {
        let t = ((pt.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        mesh.colored_vertex(pt, lerp_color(left_color, right_color, t));
    }

    let count = perimeter.len() as u32;
    for i in 0..count {
        let a = 1 + i;
        let b = 1 + ((i + 1) % count);
        mesh.add_triangle(0, a, b);
    }

    painter.add(Shape::mesh(mesh));
}

/// Static 1980s Vice City sunset postcard backdrop (delegates to the main backdrop painter).
/// 100% original vector geometry (no external assets or trademarked marks).
#[allow(dead_code)]
pub fn paint_coastal_sky_backdrop(painter: &Painter, rect: Rect, radius: f32) {
    paint_leonida_loading_backdrop(painter, rect, radius, 0.0);
}

/// Iconic 1980s Vice City sunset postcard backdrop:
/// warm layered dusk sky bands, classic horizontally-sliced retro sunset sun disc,
/// crisp layered palm tree silhouettes along the horizon, and calm dark-teal ocean water
/// with a subtle golden sun reflection.
pub fn paint_leonida_loading_backdrop(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    time_secs: f64,
) {
    if rect.width() <= 4.0 || rect.height() <= 4.0 {
        return;
    }

    let clipped = painter.with_clip_rect(rect);
    let horizon_y = rect.top() + rect.height() * 0.72;

    // 1. Warm layered dusk sky (deep plum -> warm orchid -> flamingo coral -> mango dusk)
    //    and calm dark-teal ocean below the horizon.
    let stops = [
        (0.00_f32, BG_CANVAS),
        (0.24_f32, BG_TWILIGHT),
        (0.46_f32, Color32::from_rgb(0x46, 0x22, 0x42)),
        (0.62_f32, Color32::from_rgb(0x88, 0x3A, 0x5A)),
        (0.715_f32, Color32::from_rgb(0xC6, 0x6E, 0x4E)),
        (0.72_f32, Color32::from_rgb(0x16, 0x31, 0x38)),
        (0.86_f32, Color32::from_rgb(0x11, 0x22, 0x29)),
        (1.00_f32, Color32::from_rgb(0x0D, 0x15, 0x1C)),
    ];
    let mut mesh = Mesh::default();
    for (idx, &(t, color)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * t;
        let left_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(rect.left(), y), color);
        mesh.colored_vertex(Pos2::new(rect.right(), y), color);
        if idx > 0 {
            let prev = left_idx - 2;
            mesh.add_triangle(prev, prev + 1, left_idx);
            mesh.add_triangle(prev + 1, left_idx + 1, left_idx);
        }
    }
    clipped.add(Shape::mesh(mesh));

    // 2. Classic 1980s horizontally-sliced retro sunset sun disc above the horizon
    let sun_r = (rect.height() * 0.30).clamp(18.0, 46.0);
    let sun_center = Pos2::new(rect.right() - sun_r * 2.55, horizon_y - sun_r * 0.22);

    // Subtle warm atmospheric bloom behind the sun (soft printed warmth, not neon)
    clipped.circle_filled(sun_center, sun_r * 1.45, with_alpha(ACCENT_CORAL, 24));
    clipped.circle_filled(sun_center, sun_r * 1.15, with_alpha(ACCENT_AMBER, 34));

    // Draw the sun as crisp horizontal strips so the classic retro slices are sharp and authentic
    let sun_top = sun_center.y - sun_r;
    let sun_bottom = (sun_center.y + sun_r).min(horizon_y);
    let strip_step = 1.5_f32;
    let mut y = sun_top;
    while y < sun_bottom {
        let mid_y = y + strip_step * 0.5;
        let dy = mid_y - sun_center.y;
        let v = ((dy + sun_r) / (2.0 * sun_r)).clamp(0.0, 1.0);

        // Classic 80s Miami horizontal cutout bands in the lower half of the sun
        let in_slice_gap = (v > 0.56 && v < 0.60)
            || (v > 0.67 && v < 0.72)
            || (v > 0.79 && v < 0.85)
            || (v > 0.91 && v < 0.97);

        if !in_slice_gap && dy.abs() < sun_r {
            let half_chord = (sun_r * sun_r - dy * dy).max(0.0).sqrt();
            let sun_col = if v < 0.42 {
                lerp_color(Color32::from_rgb(0xF6, 0xD2, 0x7A), ACCENT_AMBER, v / 0.42)
            } else if v < 0.76 {
                lerp_color(ACCENT_AMBER, ACCENT_CORAL, (v - 0.42) / 0.34)
            } else {
                lerp_color(ACCENT_CORAL, ACCENT_PINK, (v - 0.76) / 0.24)
            };
            let strip_rect = Rect::from_min_max(
                Pos2::new(sun_center.x - half_chord, y),
                Pos2::new(sun_center.x + half_chord, (y + strip_step + 0.3).min(horizon_y)),
            );
            clipped.rect_filled(strip_rect, CornerRadius::ZERO, sun_col);
        }
        y += strip_step;
    }

    // 3. Crisp warm golden horizon line separating dusk sky and dark-teal ocean
    clipped.line_segment(
        [Pos2::new(rect.left(), horizon_y), Pos2::new(rect.right(), horizon_y)],
        Stroke::new(1.0_f32, with_alpha(ACCENT_AMBER, 130)),
    );

    // 4. Calm dark-teal ocean shimmer with subtle golden sun reflection directly below the sun
    let water_h = (rect.bottom() - horizon_y).max(1.0);
    let refl_count = ((water_h / 5.5) as usize).clamp(3, 10);
    for i in 0..refl_count {
        let frac = (i as f32 + 0.5) / refl_count as f32;
        let ry = horizon_y + 3.0 + frac * (water_h - 5.0);
        let gentle_sway = ((time_secs * 0.45 + i as f64 * 0.9).sin() as f32) * 3.5;
        let half_w = (sun_r * (1.05 - frac * 0.72)).max(6.0);
        let alpha = ((1.0 - frac * 0.72) * 115.0) as u8;
        let refl_col = if i % 2 == 0 {
            with_alpha(ACCENT_AMBER, alpha)
        } else {
            with_alpha(ACCENT_CORAL, (alpha as f32 * 0.85) as u8)
        };
        clipped.line_segment(
            [
                Pos2::new(sun_center.x - half_w + gentle_sway, ry),
                Pos2::new(sun_center.x + half_w + gentle_sway, ry),
            ],
            Stroke::new(1.5_f32, refl_col),
        );
    }

    // 5. Crisp layered palm tree silhouettes along the right horizon (postcard composition)
    let distant_palm = Color32::from_rgb(0x23, 0x16, 0x2C);
    let fg_palm = Color32::from_rgb(0x11, 0x0C, 0x16);
    let palm_specs = [
        (rect.right() - 102.0, horizon_y + 4.0, rect.height() * 0.34, 7.0_f32, distant_palm),
        (rect.right() - 52.0, rect.bottom(), rect.height() * 0.68, -14.0_f32, fg_palm),
        (rect.right() - 18.0, rect.bottom(), rect.height() * 0.50, -7.0_f32, fg_palm),
    ];
    for (bx, by, h, lean, col) in palm_specs {
        if bx < rect.left() + 48.0 {
            continue;
        }
        let base = Pos2::new(bx, by);
        let mid1 = Pos2::new(bx + lean * 0.30, by - h * 0.36);
        let mid2 = Pos2::new(bx + lean * 0.68, by - h * 0.72);
        let crown = Pos2::new(bx + lean, by - h);
        clipped.line_segment([base, mid1], Stroke::new(3.8_f32, col));
        clipped.line_segment([mid1, mid2], Stroke::new(2.8_f32, col));
        clipped.line_segment([mid2, crown], Stroke::new(2.0_f32, col));

        let fronds = [
            (-26.0, -4.0),
            (-22.0, 9.0),
            (-14.0, -14.0),
            (0.0, -16.0),
            (13.0, -13.0),
            (23.0, -3.0),
            (19.0, 10.0),
        ];
        let scale = (h / 72.0).clamp(0.45, 1.05);
        for (fx, fy) in fronds {
            let ctrl = Pos2::new(
                crown.x + fx * scale * 0.52,
                crown.y + (fy - 6.0) * scale * 0.52,
            );
            let tip = Pos2::new(crown.x + fx * scale, crown.y + fy * scale);
            clipped.line_segment([crown, ctrl], Stroke::new(2.2_f32, col));
            clipped.line_segment([ctrl, tip], Stroke::new(1.3_f32, col));
        }
    }

    // 6. Warm espresso left-side readability scrim for crisp editorial foreground text
    let frame_r = radius.min(4.0).max(0.0);
    paint_rounded_gradient(
        &clipped,
        rect,
        frame_r,
        with_alpha(BG_CANVAS, 222),
        with_alpha(BG_CANVAS, 30),
    );

    // 7. Clean Art Deco 1px border
    clipped.rect_stroke(
        rect,
        CornerRadius::same(frame_r.round() as u8),
        Stroke::new(1.0_f32, BORDER),
        egui::StrokeKind::Inside,
    );
}

/// Classic framed rectangular loading progress bar with warm flamingo-to-mango fill
/// and subtle top edge highlight. Zero sci-fi glow.
/// Pass `Some(0.0..=1.0)` for determinate progress, or `None` for an indeterminate bar.
pub fn paint_loading_progress_bar(
    painter: &Painter,
    rect: Rect,
    progress: Option<f32>,
    time_secs: f64,
) {
    if rect.width() <= 4.0 || rect.height() <= 2.0 {
        return;
    }
    let cr = CornerRadius::same(2);

    // Matte recessed track
    painter.rect_filled(rect, cr, BG_TERMINAL);
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, BORDER),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink(1.5);
    if inner.width() <= 2.0 || inner.height() <= 1.0 {
        return;
    }

    match progress {
        Some(p) => {
            let p = p.clamp(0.0, 1.0);
            if p > 0.005 {
                let fill_rect = Rect::from_min_max(
                    inner.min,
                    Pos2::new(inner.left() + inner.width() * p, inner.bottom()),
                );
                paint_rounded_gradient(painter, fill_rect, 1.0, ACCENT_PINK, ACCENT_AMBER);

                // Subtle 1px warm ivory top sheen for a clean printed/tactile finish
                painter.line_segment(
                    [
                        Pos2::new(fill_rect.left() + 1.0, fill_rect.top() + 0.5),
                        Pos2::new(fill_rect.right() - 1.0, fill_rect.top() + 0.5),
                    ],
                    Stroke::new(1.0_f32, with_alpha(TEXT_PRIMARY, 55)),
                );
            }
        }
        None => {
            // Steady, grounded indeterminate coral-to-gold bar
            let phase = (time_secs * 0.42).fract() as f32;
            let bar_w = (inner.width() * 0.30).max(36.0);
            let travel = inner.width() + bar_w;
            let x0 = (inner.left() - bar_w + travel * phase).max(inner.left());
            let x1 = (inner.left() + travel * phase).min(inner.right());
            if x1 > x0 + 2.0 {
                let seg = Rect::from_min_max(
                    Pos2::new(x0, inner.top()),
                    Pos2::new(x1, inner.bottom()),
                );
                paint_rounded_gradient(painter, seg, 1.0, ACCENT_PINK, ACCENT_AMBER);
            }
        }
    }
}

/// Tactile handcrafted Vice City PLAY button — crisp rectangular Art Deco frame,
/// warm flamingo-to-gold fill, clear hover/press states, zero outer neon glow.
pub fn paint_play_button(
    ui: &mut Ui,
    label: &str,
    sublabel: Option<&str>,
    running: bool,
    enabled: bool,
    time_secs: f64,
) -> Response {
    let desired_size = Vec2::new(186.0, 44.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(desired_size, sense);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let cr = CornerRadius::same(3);

        if enabled {
            let (left_c, right_c, border_c) = if running {
                let c1 = Color32::from_rgb(0x28, 0x7A, 0x7A);
                let c2 = ACCENT_CYAN;
                let border = if hovered { TEXT_PRIMARY } else { Color32::from_rgb(0x52, 0xC0, 0xC0) };
                (c1, c2, border)
            } else if pressed {
                (
                    Color32::from_rgb(0xB8, 0x42, 0x6C),
                    Color32::from_rgb(0xBF, 0x7B, 0x34),
                    ACCENT_AMBER,
                )
            } else if hovered {
                (
                    Color32::from_rgb(0xEC, 0x6A, 0x98),
                    Color32::from_rgb(0xEE, 0xA8, 0x56),
                    TEXT_PRIMARY,
                )
            } else {
                (ACCENT_PINK, ACCENT_AMBER, with_alpha(TEXT_PRIMARY, 110))
            };

            paint_rounded_gradient(painter, rect, 3.0, left_c, right_c);

            // Subtle 1px top highlight inside the button for tactile keycap/card craft
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 2.0, rect.top() + 1.0),
                    Pos2::new(rect.right() - 2.0, rect.top() + 1.0),
                ],
                Stroke::new(1.0_f32, with_alpha(TEXT_PRIMARY, if hovered { 95 } else { 55 })),
            );

            painter.rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, border_c),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_filled(rect, cr, BG_CARD_INNER);
            painter.rect_stroke(
                rect,
                cr,
                Stroke::new(1.0_f32, BORDER),
                egui::StrokeKind::Inside,
            );
        }

        let fg = if enabled { Color32::from_rgb(0xFF, 0xFC, 0xF7) } else { TEXT_DIM };
        let press_y = if pressed { 1.0 } else { 0.0 };

        // Left icon: classic solid play triangle or understated live square indicator
        let icon_center = Pos2::new(rect.left() + 25.0, rect.center().y + press_y);
        if running {
            let breath = ((time_secs * 2.2).sin() * 0.5 + 0.5) as f32;
            let ind_alpha = (180.0 + 75.0 * breath) as u8;
            let sq = Rect::from_center_size(icon_center, Vec2::splat(9.0));
            painter.rect_filled(sq, CornerRadius::same(1), with_alpha(fg, ind_alpha));
        } else {
            let tri = vec![
                Pos2::new(icon_center.x - 4.5, icon_center.y - 6.0),
                Pos2::new(icon_center.x + 6.5, icon_center.y),
                Pos2::new(icon_center.x - 4.5, icon_center.y + 6.0),
            ];
            painter.add(Shape::convex_polygon(tri, fg, Stroke::NONE));
        }

        let text_left = rect.left() + 43.0;
        let shadow_col = with_alpha(BG_TERMINAL, 150);
        if let Some(sub) = sublabel {
            let title_pos = Pos2::new(text_left, rect.center().y - 7.0 + press_y);
            if enabled {
                painter.text(
                    title_pos + Vec2::new(0.0, 1.0),
                    egui::Align2::LEFT_CENTER,
                    label,
                    FontId::new(14.5, FontFamily::Proportional),
                    shadow_col,
                );
            }
            painter.text(
                title_pos,
                egui::Align2::LEFT_CENTER,
                label,
                FontId::new(14.5, FontFamily::Proportional),
                fg,
            );
            painter.text(
                Pos2::new(text_left, rect.center().y + 8.5 + press_y),
                egui::Align2::LEFT_CENTER,
                sub,
                FontId::new(11.0, FontFamily::Proportional),
                with_alpha(fg, 225),
            );
        } else {
            let title_pos = Pos2::new(text_left, rect.center().y + press_y);
            if enabled {
                painter.text(
                    title_pos + Vec2::new(0.0, 1.0),
                    egui::Align2::LEFT_CENTER,
                    label,
                    FontId::new(15.5, FontFamily::Proportional),
                    shadow_col,
                );
            }
            painter.text(
                title_pos,
                egui::Align2::LEFT_CENTER,
                label,
                FontId::new(15.5, FontFamily::Proportional),
                fg,
            );
        }
    }

    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Crisp, flat editorial status tag (3px corners, 1px border, solid square indicator).
pub fn status_pill(ui: &mut Ui, label: &str, color: Color32) {
    Frame::new()
        .fill(lerp_color(BG_CARD_INNER, color, 0.14))
        .stroke(Stroke::new(1.0_f32, with_alpha(color, 150)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                let sq = Rect::from_center_size(dot_rect.center(), Vec2::splat(5.0));
                ui.painter().rect_filled(sq, CornerRadius::same(1), color);
                ui.add(
                    egui::Label::new(egui::RichText::new(label).size(12.0).color(TEXT_PRIMARY))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
        });
}

/// Crisp, flat editorial tag (3px corners, subtle 1px border, high-contrast ivory text).
pub fn badge_pill(ui: &mut Ui, label: &str, color: Color32) {
    Frame::new()
        .fill(lerp_color(BG_CARD_INNER, color, 0.16))
        .stroke(Stroke::new(1.0_f32, with_alpha(color, 145)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(label).size(11.5).color(TEXT_PRIMARY))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

pub fn accent_button(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let fill = lerp_color(BG_CARD_INNER, color, 0.82);
    let btn = egui::Button::new(
        egui::RichText::new(label).strong().color(Color32::from_rgb(0xFF, 0xFC, 0xF7)),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0_f32, color))
    .corner_radius(CornerRadius::same(3));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn secondary_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(TEXT_PRIMARY))
        .fill(BG_CARD_INNER)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(3));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    let fill = lerp_color(BG_CARD_INNER, STATUS_ERR, 0.80);
    let btn = egui::Button::new(
        egui::RichText::new(label).strong().color(Color32::from_rgb(0xFF, 0xFC, 0xF7)),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0_f32, STATUS_ERR))
    .corner_radius(CornerRadius::same(3));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn segmented_pill(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> Response {
    let fill = if active { lerp_color(BG_CARD_INNER, accent, 0.22) } else { BG_CARD_INNER };
    let stroke_color = if active { accent } else { BORDER };
    let text_color = if active { TEXT_PRIMARY } else { TEXT_MUTED };
    let mut rt = egui::RichText::new(label).size(12.5).color(text_color);
    if active {
        rt = rt.strong();
    }
    let btn = egui::Button::new(rt)
        .fill(fill)
        .stroke(Stroke::new(if active { 1.4 } else { 1.0_f32 }, stroke_color))
        .corner_radius(CornerRadius::same(3));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn section_heading(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(16.0).strong().color(TEXT_PRIMARY));
    if !subtitle.is_empty() {
        ui.label(egui::RichText::new(subtitle).size(12.5).color(TEXT_MUTED));
    }
}

/// Procedural 32x32 RGBA 1980s Vice City sunset circle app icon (no external asset files).
pub fn generate_app_icon() -> egui::IconData {
    let size: u32 = 32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let half = (size as f32 - 1.0) * 0.5;
    let outer_r = 15.2_f32;
    let ring_inner_r = 13.5_f32;
    let sun_r = 10.6_f32;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - half;
            let dy = y as f32 - half;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;

            if dist > outer_r + 0.8 {
                continue;
            }

            let alpha_edge = ((outer_r + 0.8 - dist) / 1.2).clamp(0.0, 1.0);
            let t_y = (y as f32 / (size - 1) as f32).clamp(0.0, 1.0);
            let t_x = (x as f32 / (size - 1) as f32).clamp(0.0, 1.0);

            let sky_color = lerp_color(BG_TWILIGHT, BG_CANVAS, t_y);
            let rim_a = lerp_color(ACCENT_AMBER, ACCENT_PINK, t_y);
            let rim_color = lerp_color(rim_a, ACCENT_CYAN, t_x * 0.65);
            let rim_blend = ((dist - (ring_inner_r - 0.6)) / 1.2).clamp(0.0, 1.0);
            let mut color = lerp_color(sky_color, rim_color, rim_blend);

            // Warm 80s sliced sunset disc
            let sun_dy = dy + 1.0;
            let sun_dist = (dx * dx + sun_dy * sun_dy).sqrt();
            if dist < ring_inner_r {
                if sun_dist > sun_r && sun_dist < sun_r + 3.0 {
                    let glow = (1.0 - (sun_dist - sun_r) / 3.0).clamp(0.0, 1.0);
                    color = lerp_color(color, ACCENT_CORAL, glow * glow * 0.28);
                } else if sun_dist <= sun_r {
                    let sun_v = ((sun_dy + sun_r) / (2.0 * sun_r)).clamp(0.0, 1.0);
                    let is_cut = (y == 19) || (y == 22) || (y == 24);
                    if !is_cut {
                        let sun_col = if sun_v < 0.45 {
                            lerp_color(
                                Color32::from_rgb(0xF6, 0xD2, 0x7A),
                                ACCENT_AMBER,
                                sun_v / 0.45,
                            )
                        } else if sun_v < 0.78 {
                            lerp_color(ACCENT_AMBER, ACCENT_CORAL, (sun_v - 0.45) / 0.33)
                        } else {
                            lerp_color(ACCENT_CORAL, ACCENT_PINK, (sun_v - 0.78) / 0.22)
                        };
                        let sun_aa = ((sun_r - sun_dist) / 1.1).clamp(0.0, 1.0);
                        color = lerp_color(color, sun_col, sun_aa);
                    }
                }
            }

            // Vintage ocean-teal water horizon & golden reflection
            if dist < ring_inner_r - 0.8 {
                if y == 25 {
                    color = lerp_color(color, ACCENT_CYAN, 0.85);
                } else if y == 27 && dx.abs() < 6.0 {
                    color = lerp_color(color, ACCENT_AMBER, 0.55);
                }
            }

            rgba[idx] = color.r();
            rgba[idx + 1] = color.g();
            rgba[idx + 2] = color.b();
            rgba[idx + 3] = (alpha_edge * 255.0).round() as u8;
        }
    }

    egui::IconData { rgba, width: size, height: size }
}
