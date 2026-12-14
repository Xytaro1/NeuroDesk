use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, Visuals};

/// Authentic Autodesk Fusion 360 (Dark Grey) + KOMPAS-3D v22 Dark Theme Palette.
pub struct CadPalette;

impl CadPalette {
    /// Top app bar & status bar deepest neutral slate grey
    pub const HEADER_BG: Color32 = Color32::from_rgb(30, 33, 38);       // #1E2126
    /// Main Ribbon toolbar background
    pub const RIBBON_BG: Color32 = Color32::from_rgb(43, 47, 54);       // #2B2F36
    /// Left Structure Browser & Right Properties panel background
    pub const PANEL_BG: Color32 = Color32::from_rgb(37, 40, 46);        // #25282E
    /// Card / Group box background inside panels
    pub const GROUP_BG: Color32 = Color32::from_rgb(46, 50, 58);        // #2E323A
    /// Input field / DragValue dark recessed fill
    pub const INPUT_BG: Color32 = Color32::from_rgb(27, 30, 35);        // #1B1E23
    /// Button idle background
    pub const BTN_IDLE: Color32 = Color32::from_rgb(52, 57, 66);        // #343942
    /// Button hover background
    pub const BTN_HOVER: Color32 = Color32::from_rgb(66, 72, 84);       // #424854
    /// Subtle panel separator stroke
    pub const BORDER: Color32 = Color32::from_rgb(60, 65, 75);          // #3C414B

    /// Primary CAD steel-blue accent (Fusion 360 / AutoCAD active command blue)
    pub const ACCENT_BLUE: Color32 = Color32::from_rgb(58, 138, 224);   // #3A8AE0
    pub const ACCENT_BLUE_DIM: Color32 = Color32::from_rgb(41, 88, 140);
    /// Warm CAD selection / construction amber-orange (Fusion 360 / KOMPAS-3D highlight)
    pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(240, 140, 42); // #F08C2A
    /// Confirm / Finish Sketch CAD green
    pub const ACCENT_GREEN: Color32 = Color32::from_rgb(68, 178, 108);

    /// Primary UI text
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(222, 226, 234); // #DEE2EA
    /// Muted label / group subtitle text
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(144, 151, 164);   // #9097A4

    /// Standard CAD Coordinate Axis colors
    pub const AXIS_X: Color32 = Color32::from_rgb(228, 76, 76);
    pub const AXIS_Y: Color32 = Color32::from_rgb(86, 198, 98);
    pub const AXIS_Z: Color32 = Color32::from_rgb(76, 148, 238);
}

pub fn apply_cad_dark_grey_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();

    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(12.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(12.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(14.5));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));

    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(8);

    let mut visuals = Visuals::dark();
    visuals.panel_fill = CadPalette::PANEL_BG;
    visuals.window_fill = CadPalette::PANEL_BG;
    visuals.extreme_bg_color = CadPalette::INPUT_BG;
    visuals.faint_bg_color = CadPalette::GROUP_BG;
    visuals.override_text_color = Some(CadPalette::TEXT_PRIMARY);

    let cr = CornerRadius::same(3);
    visuals.window_corner_radius = CornerRadius::same(4);

    visuals.widgets.noninteractive.bg_fill = CadPalette::PANEL_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CadPalette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, CadPalette::TEXT_MUTED);
    visuals.widgets.noninteractive.corner_radius = cr;

    visuals.widgets.inactive.bg_fill = CadPalette::BTN_IDLE;
    visuals.widgets.inactive.weak_bg_fill = CadPalette::BTN_IDLE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, CadPalette::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, CadPalette::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = cr;

    visuals.widgets.hovered.bg_fill = CadPalette::BTN_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CadPalette::BTN_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, CadPalette::ACCENT_BLUE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = cr;

    visuals.widgets.active.bg_fill = CadPalette::ACCENT_BLUE_DIM;
    visuals.widgets.active.weak_bg_fill = CadPalette::ACCENT_BLUE_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, CadPalette::ACCENT_BLUE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = cr;

    visuals.selection.bg_fill = CadPalette::ACCENT_BLUE_DIM;
    visuals.selection.stroke = Stroke::new(1.0, CadPalette::ACCENT_BLUE);

    style.visuals = visuals;
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}
