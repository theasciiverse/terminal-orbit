use std::collections::HashMap;
use std::f64::consts::PI;

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use crate::autopilot::AutopilotMode;
use crate::constants::KM_TO_UNITS1;
use crate::math::Vec3;
use crate::renderer::projection::OrbitShot;
use crate::renderer::{
    canvas::BrailleCanvas,
    planets::{draw_single_planet, planet_color},
    projection::Camera,
    stars::{draw_constellation_lines, draw_stars, CONSTELLATION_LABELS},
    texture::PlanetTexture,
    viewport::{draw_enemy_ships, draw_friendly_ships, draw_junk, draw_player_ship_3p},
};
use crate::types::World;
use crate::ui::console::active_lines;

use super::radar::render_radar;

const HUD_HEIGHT: u16 = 12;
/// Distance behind the ship for the third-person camera.
const CAM_3P_DIST:   f64 = 2.0;
/// Height above the ship for the third-person camera.
const CAM_3P_HEIGHT: f64 = 0.5;
/// Player ship drawing scale for the plain third-person camera (~1 unit across).
const CAM_3P_SHIP_SCALE: f64 = 0.12;

pub fn render(
    frame: &mut Frame,
    world: &World,
    stars: &[(Vec3, f32)],
    dense: bool,
    show_orrery: bool,
    show_names: bool,
    paused: bool,
    show_texture: bool,
    textures: &HashMap<String, PlanetTexture>,
    orbit_cam: bool,
    orbit_shot: OrbitShot,
    autopilot: AutopilotMode,
    show_lines: bool,
) {
    let area = frame.area();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(5), Constraint::Length(HUD_HEIGHT)])
        .split(area);

    render_viewport(frame, chunks[0], world, stars, dense, show_orrery, show_names, show_texture, textures, orbit_cam, orbit_shot, autopilot, show_lines);
    render_hud(frame, chunks[1], world, autopilot);

    if paused {
        render_pause_overlay(frame, area);
    }
}

fn render_viewport(
    frame: &mut Frame,
    area: Rect,
    world: &World,
    stars: &[(Vec3, f32)],
    dense: bool,
    show_orrery: bool,
    show_names: bool,
    show_texture: bool,
    textures: &HashMap<String, PlanetTexture>,
    orbit_cam: bool,
    orbit_shot: OrbitShot,
    autopilot: AutopilotMode,
    show_lines: bool,
) {
    if show_orrery {
        crate::ui::orrery::render_orrery(frame, area, world, show_names);
        return;
    }

    let w_dots = area.width as u32 * 2;
    let h_dots = area.height as u32 * 4;
    if w_dots == 0 || h_dots == 0 {
        return;
    }

    // In standard orbit the camera and ship drawing scale with the planet.
    let std_orbit = match autopilot {
        m if orbit_cam => m.planet().and_then(|i| world.planets.get(i)),
        _ => None,
    };
    let ship_scale = match std_orbit {
        Some(p) => p.radius * crate::renderer::projection::STD_ORBIT_SHIP_SCALE,
        None => CAM_3P_SHIP_SCALE,
    };

    let camera = if let Some(planet) = std_orbit {
        Camera::standard_orbit(
            world.player.pos,
            world.player.view,
            planet.pos,
            planet.radius,
            orbit_shot,
            w_dots,
            h_dots,
        )
    } else if orbit_cam {
        // Focus point: the orbited planet, or a point far ahead if no autopilot.
        let focus = autopilot.planet()
            .and_then(|i| world.planets.get(i))
            .map(|p| p.pos)
            .unwrap_or_else(|| world.player.pos + world.player.view * 200.0);
        Camera::third_person(
            world.player.pos,
            world.player.view,
            world.player.up,
            focus,
            w_dots,
            h_dots,
            CAM_3P_DIST,
            CAM_3P_HEIGHT,
        )
    } else {
        Camera::from_player(&world.player, w_dots, h_dots)
    };

    let mut c_stars_bright = BrailleCanvas::new(w_dots, h_dots);
    let mut c_stars_medium = BrailleCanvas::new(w_dots, h_dots);
    let mut c_stars_dim    = BrailleCanvas::new(w_dots, h_dots);
    let mut c_lines    = BrailleCanvas::new(w_dots, h_dots);
    let mut c_junk     = BrailleCanvas::new(w_dots, h_dots);
    let mut c_player   = BrailleCanvas::new(w_dots, h_dots);
    let mut c_friendly = BrailleCanvas::new(w_dots, h_dots);
    let mut c_enemy    = BrailleCanvas::new(w_dots, h_dots);
    let mut c_fx       = BrailleCanvas::new(w_dots, h_dots);

    draw_stars(&mut c_stars_bright, &mut c_stars_medium, &mut c_stars_dim, &camera, stars, dense);
    if show_lines {
        draw_constellation_lines(&mut c_lines, &camera);
    }
    // In first-person mode junk drifts with player velocity; in orbit cam keep it static.
    let junk_vel = if orbit_cam { Vec3::zero() } else { world.player.vel };
    draw_junk(&mut c_junk, &camera, junk_vel, world.abs_t);
    // Draw player ship wireframe in third-person.
    if orbit_cam {
        draw_player_ship_3p(&mut c_player, &camera, &world.player, ship_scale);
    }
    draw_friendly_ships(&mut c_friendly, &camera, world);
    draw_enemy_ships(&mut c_enemy, &camera, world);
    crate::combat::explosions::draw_missiles(&mut c_fx, &camera, world);
    crate::combat::explosions::draw_booms(&mut c_fx, &camera, world);

    // Build one canvas per planet with its own color (skip in texture mode: texture covers them).
    let mut planet_canvases: Vec<(BrailleCanvas, Color)> = Vec::new();
    if !show_texture {
        for p in 0..world.planets.len() {
            let planet = &world.planets[p];
            if planet.hidden || planet.radius <= 0.0 {
                continue;
            }
            let mut c = BrailleCanvas::new(w_dots, h_dots);
            draw_single_planet(&mut c, &camera, p, world);
            let color = planet_color(&planet.name);
            planet_canvases.push((c, color));
        }
    }

    // Base layers: dim stars, then brighter stars, then lines.
    let mut layers: Vec<(&BrailleCanvas, Color)> = vec![
        (&c_stars_dim,    Color::Rgb(80,  80,  80)),
        (&c_stars_medium, Color::Rgb(180, 180, 180)),
        (&c_lines,        Color::Rgb(45,  55,  95)),
        (&c_stars_bright, Color::White),
        (&c_junk,         Color::DarkGray),
    ];

    // Insert planet layers (each with its own color).
    for (c, color) in &planet_canvases {
        layers.push((c, *color));
    }

    // Player ship (third-person), then other ships and FX on top.
    if orbit_cam {
        layers.push((&c_player, Color::Cyan));
    }
    layers.push((&c_friendly, Color::Green));
    layers.push((&c_enemy,    Color::Red));
    layers.push((&c_fx,       Color::Yellow));

    render_colored_layers(frame, area, &layers);

    // Constellation name labels: only when both lines and names are enabled.
    if show_lines && show_names {
        render_constellation_labels(frame, area, &camera);
    }

    // Optional texture overlay on planets.
    if show_texture {
        render_planets_textured(frame, area, world, &camera, textures);
        // Re-stamp ship wireframe on top: the texture pass overwrites braille chars.
        if orbit_cam {
            render_braille_direct(frame, area, &c_player, Color::Cyan);
        }
    }

    render_console_overlay(frame, area, world);

    if show_names {
        render_3d_name_overlays(frame, area, world, &camera);
    }
}

/// Raycast a sphere at `center` with `radius` from `ray_origin` in direction `ray_dir` (unit).
/// Returns the distance t to the first intersection, or None if no hit.
fn raycast_planet(ray_origin: Vec3, ray_dir: Vec3, center: Vec3, radius: f64) -> Option<f64> {
    let oc = ray_origin - center;
    let b = 2.0 * oc.dot(ray_dir);
    let c = oc.dot(oc) - radius * radius;
    let discriminant = b * b - 4.0 * c;
    if discriminant < 0.0 {
        return None;
    }
    let sqrt_d = discriminant.sqrt();
    let t1 = (-b - sqrt_d) * 0.5;
    let t2 = (-b + sqrt_d) * 0.5;
    if t1 > 0.001 { Some(t1) }
    else if t2 > 0.001 { Some(t2) }
    else { None }
}

/// How a planet's surface is drawn inside its rim (the rim is always Braille).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextureMode { Half, Quarters, Sextants, Mosaic, Braille, Blocks }

impl TextureMode {
    pub const ALL: [TextureMode; 6] = [
        TextureMode::Half, TextureMode::Quarters, TextureMode::Sextants,
        TextureMode::Mosaic, TextureMode::Braille, TextureMode::Blocks,
    ];
    pub fn name(self) -> &'static str {
        match self {
            TextureMode::Half     => "half blocks",
            TextureMode::Quarters => "quarters",
            TextureMode::Sextants => "sextants",
            TextureMode::Mosaic   => "mosaic (blocks, sextants and wedges)",
            TextureMode::Braille  => "Braille on colour",
            TextureMode::Blocks   => "blocks",
        }
    }
    /// The word saved in the config file.
    pub fn key(self) -> &'static str {
        match self {
            TextureMode::Half     => "half",
            TextureMode::Quarters => "quarters",
            TextureMode::Sextants => "sextants",
            TextureMode::Mosaic   => "mosaic",
            TextureMode::Braille  => "braille",
            TextureMode::Blocks   => "blocks",
        }
    }
    pub fn from_key(key: &str) -> Option<TextureMode> {
        TextureMode::ALL.iter().copied().find(|m| m.key() == key)
    }
    /// Samples per cell, (columns, rows).
    fn grid(self) -> (usize, usize) {
        match self {
            TextureMode::Half     => (1, 2),
            TextureMode::Quarters => (2, 2),
            TextureMode::Sextants => (2, 3),
            TextureMode::Mosaic   => (super::mosaic::SX, super::mosaic::SY),
            TextureMode::Braille  => (2, 4),
            TextureMode::Blocks   => (1, 1),
        }
    }
}

static TEXTURE_MODE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn texture_mode() -> TextureMode {
    TextureMode::ALL[TEXTURE_MODE.load(std::sync::atomic::Ordering::Relaxed) % TextureMode::ALL.len()]
}

pub fn set_texture_mode(m: TextureMode) {
    let i = TextureMode::ALL.iter().position(|x| *x == m).unwrap_or(0);
    TEXTURE_MODE.store(i, std::sync::atomic::Ordering::Relaxed);
}

/// Step to the next drawing mode (the R key) and return it.
pub fn cycle_texture_mode() -> TextureMode {
    let n = (TEXTURE_MODE.load(std::sync::atomic::Ordering::Relaxed) + 1) % TextureMode::ALL.len();
    TEXTURE_MODE.store(n, std::sync::atomic::Ordering::Relaxed);
    TextureMode::ALL[n]
}

/// One cell from its samples (row by row, left to right): the samples are split
/// into a lighter and a darker group, the glyph shows the lighter ones in the
/// foreground colour over the darker ones' background colour.
fn two_colour_glyph(mode: TextureMode, s: &[(u8, u8, u8)]) -> (char, Color, Color) {
    let lum = |c: &(u8, u8, u8)| 0.299 * c.0 as f64 + 0.587 * c.1 as f64 + 0.114 * c.2 as f64;
    let avg = |v: &[(u8, u8, u8)]| -> Color {
        let n = v.len().max(1) as u32;
        let (r, g, b) = v.iter().fold((0u32, 0u32, 0u32), |a, c| (a.0 + c.0 as u32, a.1 + c.1 as u32, a.2 + c.2 as u32));
        Color::Rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
    };
    if mode == TextureMode::Blocks || s.len() == 1 {
        let c = avg(s);
        return ('█', c, c);
    }
    let mean = s.iter().map(lum).sum::<f64>() / s.len() as f64;
    let mut mask = 0usize;
    let (mut light, mut dark) = (Vec::new(), Vec::new());
    for (i, c) in s.iter().enumerate() {
        if lum(c) >= mean { mask |= 1 << i; light.push(*c); } else { dark.push(*c); }
    }
    let full = (1usize << s.len()) - 1;
    if mask == full || mask == 0 {
        let c = avg(s);
        return ('█', c, c);
    }
    let ch = match mode {
        TextureMode::Half => if mask == 1 { '▀' } else { '▄' },
        TextureMode::Quarters => [' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛',
                                  '▗', '▚', '▐', '▜', '▄', '▙', '▟', '█'][mask],
        TextureMode::Sextants => match mask {
            21 => '▌',
            42 => '▐',
            m => {
                let skip = (m > 21) as u32 + (m > 42) as u32;
                char::from_u32(0x1FB00 + m as u32 - 1 - skip).unwrap_or('█')
            }
        },
        TextureMode::Braille => {
            // samples come row by row as (col 0, col 1); map to dot bits
            const BIT: [u32; 8] = [0x01, 0x08, 0x02, 0x10, 0x04, 0x20, 0x40, 0x80];
            let bits = (0..8).filter(|i| mask & (1 << i) != 0).map(|i| BIT[i]).sum::<u32>();
            char::from_u32(0x2800 + bits).unwrap_or('█')
        }
        TextureMode::Blocks | TextureMode::Mosaic => '█',
    };
    (ch, avg(&light), avg(&dark))
}

/// Render textured planets by raycasting every viewport cell against all planet spheres.
/// No bounding box: correct for any viewing angle, handles partial off-screen planets.
fn render_planets_textured(
    frame: &mut Frame,
    area: Rect,
    world: &World,
    camera: &Camera,
    textures: &HashMap<String, PlanetTexture>,
) {
    if area.width == 0 || area.height == 0 { return; }

    // Cull planets that are completely behind the camera.
    struct VisiblePlanet<'a> {
        planet: &'a crate::types::Planet,
        texture: Option<&'a PlanetTexture>,
        sun_dir: Vec3,
    }
    let sol_pos = world.planets.first().map(|p| p.pos).unwrap_or(Vec3::zero());
    let visible: Vec<VisiblePlanet> = world.planets.iter().filter_map(|planet| {
        if planet.hidden || planet.radius <= 0.0 { return None; }
        let dp = planet.pos - camera.pos;
        let fwd = dp.dot(camera.view);
        // Keep if any part of the sphere is in front: fwd + radius > 0
        if fwd + planet.radius <= 0.001 { return None; }
        let dist = dp.mag2().sqrt();
        let tex = textures.get(&planet.name.to_lowercase());
        let sun_dir = if dist > 0.001 { (sol_pos - planet.pos).normalize() } else { camera.view };
        Some(VisiblePlanet { planet, texture: tex, sun_dir })
    }).collect();

    if visible.is_empty() { return; }

    let w = area.width as f64;
    let h = area.height as f64;

    // Colour of the nearest planet seen along the ray through viewport point
    // (fx, fy), measured in cells from the top left; None for empty space.
    let sample = |fx: f64, fy: f64| -> Option<(u8, u8, u8)> {
        let ndc_x = (fx / w) * 2.0 - 1.0;
        let ndc_y = 1.0 - (fy / h) * 2.0;
        let ray_dir = (camera.view
            + camera.right * (ndc_x * camera.aspect / camera.fov_scale)
            + camera.up    * (ndc_y           / camera.fov_scale))
            .normalize();

        let mut best_t = f64::MAX;
        let mut best: Option<(u8, u8, u8)> = None;
        for vp in &visible {
            let Some(t) = raycast_planet(camera.pos, ray_dir, vp.planet.pos, vp.planet.radius) else { continue };
            if t >= best_t { continue; }
            best_t = t;

            let hit    = camera.pos + ray_dir * t;
            let normal = (hit - vp.planet.pos) / vp.planet.radius;

            // Rotate normal by planet oblicity (X-axis) before UV mapping.
            let ob  = vp.planet.oblicity.to_radians();
            let nx  = normal.x;
            let ny  = normal.y * ob.cos() + normal.z * ob.sin();
            let nz  = -normal.y * ob.sin() + normal.z * ob.cos();
            let u   = (nx.atan2(nz) + PI) / (2.0 * PI);
            let v   = (ny.asin() + PI / 2.0) / PI;

            let diffuse    = normal.dot(vp.sun_dir).max(0.0);
            // 0.40 ambient so the night side stays visible in cinematic view.
            let brightness = (0.40 + diffuse * 0.60).min(1.0);

            let (r, g, b) = if let Some(tex) = vp.texture {
                tex.sample(u, v)
            } else {
                match planet_color(&vp.planet.name) {
                    Color::Rgb(r, g, b) => (r, g, b),
                    _ => (120, 120, 120),
                }
            };
            best = Some((
                (r as f64 * brightness) as u8,
                (g as f64 * brightness) as u8,
                (b as f64 * brightness) as u8,
            ));
        }
        best
    };

    fn average(cols: &[(u8, u8, u8)]) -> Color {
        let n = cols.len().max(1) as u32;
        let (r, g, b) = cols.iter().fold((0u32, 0u32, 0u32), |a, c| {
            (a.0 + c.0 as u32, a.1 + c.1 as u32, a.2 + c.2 as u32)
        });
        Color::Rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
    }

    // Braille dot bits by (column, row) inside a cell.
    const DOT: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

    // One cell: its character, colour and (for the surface) background, or
    // None where no planet is seen.
    let mode = texture_mode();
    let cell_out = |cx: u16, cy: u16| -> Option<(char, Color, Option<Color>)> {
        // Eight samples per cell, one per Braille dot.
        let mut hits = [[None; 4]; 2];
        let mut n_hit = 0;
        for (col, hits_col) in hits.iter_mut().enumerate() {
            for (row, hit) in hits_col.iter_mut().enumerate() {
                let fx = cx as f64 + 0.25 + 0.5 * col as f64;
                let fy = cy as f64 + 0.125 + 0.25 * row as f64;
                *hit = sample(fx, fy);
                if hit.is_some() { n_hit += 1; }
            }
        }
        if n_hit == 0 { return None; }

        if mode == TextureMode::Mosaic {
            // Sample the cell on the mosaic grid. All of it on the planet:
            // the best character in two colours. Part of it: the edge as a
            // shape against space, in the planet's colour.
            use super::mosaic::{N, SX, SY};
            let mut s = [(0u8, 0u8, 0u8); N];
            let mut hit = 0u32;
            let mut cols = Vec::with_capacity(N);
            for r in 0..SY {
                for c in 0..SX {
                    let fx = cx as f64 + (c as f64 + 0.5) / SX as f64;
                    let fy = cy as f64 + (r as f64 + 0.5) / SY as f64;
                    if let Some(col) = sample(fx, fy) {
                        hit |= 1 << (r * SX + c);
                        s[r * SX + c] = col;
                        cols.push(col);
                    }
                }
            }
            if hit == (1 << N) - 1 {
                let (ch, f, b) = super::mosaic::best(&s);
                return Some((ch, Color::Rgb(f.0, f.1, f.2), Some(Color::Rgb(b.0, b.1, b.2))));
            }
            return super::mosaic::best_outline(hit).map(|ch| (ch, average(&cols), None));
        }

        if n_hit == 8 {
            // Inside the planet: the surface in the chosen drawing mode.
            let (gc, gr) = mode.grid();
            let samples: Vec<(u8, u8, u8)> = if mode == TextureMode::Braille {
                // Reuse the eight dot samples, in the glyph's bit order.
                (0..4).flat_map(|r| (0..2).map(move |c| (c, r)))
                    .map(|(c, r)| hits[c][r].unwrap_or((0, 0, 0))).collect()
            } else {
                let mut v = Vec::with_capacity(gc * gr);
                for r in 0..gr {
                    for c in 0..gc {
                        let fx = cx as f64 + (c as f64 + 0.5) / gc as f64;
                        let fy = cy as f64 + (r as f64 + 0.5) / gr as f64;
                        v.push(sample(fx, fy).unwrap_or((0, 0, 0)));
                    }
                }
                v
            };
            let (ch, fg, bg) = two_colour_glyph(mode, &samples);
            return Some((ch, fg, Some(bg)));
        }

        // The rim: Braille dots where the planet is, so the edge is drawn as
        // finely as the stars and ships around it.
        let mut bits = 0u8;
        let mut cols = Vec::with_capacity(8);
        for col in 0..2 {
            for row in 0..4 {
                if let Some(c) = hits[col][row] {
                    bits |= DOT[col][row];
                    cols.push(c);
                }
            }
        }
        Some((char::from_u32(0x2800 + bits as u32).unwrap_or(' '), average(&cols), None))
    };

    // The rows are shared out over the processor's cores.
    let (wd, ht) = (area.width, area.height);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(ht as usize).max(1);
    let per = (ht as usize).div_ceil(threads);
    let out: Vec<Vec<Option<(char, Color, Option<Color>)>>> = std::thread::scope(|sc| {
        let cell_out = &cell_out;
        let jobs: Vec<_> = (0..threads).map(|t| {
            sc.spawn(move || {
                let (y0, y1) = ((t * per) as u16, (((t + 1) * per).min(ht as usize)) as u16);
                (y0..y1).flat_map(|cy| (0..wd).map(move |cx| (cx, cy)))
                    .map(|(cx, cy)| cell_out(cx, cy)).collect::<Vec<_>>()
            })
        }).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
    });

    let buf = frame.buffer_mut();
    for (i, got) in out.into_iter().flatten().enumerate() {
        let Some((ch, fg, bg)) = got else { continue };
        let (cx, cy) = ((i % wd as usize) as u16, (i / wd as usize) as u16);
        let Some(cell) = buf.cell_mut(ratatui::layout::Position { x: area.x + cx, y: area.y + cy }) else { continue };
        cell.set_char(ch);
        cell.set_fg(fg);
        if let Some(bg) = bg { cell.set_bg(bg); }
    }
}

/// Render constellation name labels at their centroid positions.
fn render_constellation_labels(frame: &mut Frame, area: Rect, camera: &Camera) {
    for &(name, ra_h, dec_deg) in CONSTELLATION_LABELS {
        let ra  = ra_h  * std::f32::consts::PI / 12.0;
        let dec = dec_deg * std::f32::consts::PI / 180.0;
        let dir = crate::math::Vec3::new(
            (dec.cos() * ra.cos()) as f64,
            (dec.cos() * ra.sin()) as f64,
            dec.sin() as f64,
        );
        let Some((dx, dy)) = camera.project_direction(dir) else { continue };
        // Convert braille-dot coords to terminal cell coords.
        let cell_x = area.x + (dx / 2) as u16;
        let cell_y = area.y + (dy / 4) as u16;
        let w = name.chars().count() as u16;
        if cell_y < area.y + area.height && cell_x + w <= area.x + area.width {
            let r = Rect { x: cell_x, y: cell_y, width: w, height: 1 };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    name,
                    Style::default().fg(Color::Rgb(90, 100, 160)),
                )),
                r,
            );
        }
    }
}

/// Write non-empty braille cells from `canvas` directly to the frame buffer.
/// Used to stamp a wireframe layer on top of texture pixels after the texture pass.
fn render_braille_direct(frame: &mut Frame, area: Rect, canvas: &BrailleCanvas, color: Color) {
    let rows = canvas.rows();
    let buf = frame.buffer_mut();
    for (row_idx, row_str) in rows.iter().enumerate() {
        let screen_y = area.y + row_idx as u16;
        if screen_y >= area.y + area.height { break; }
        for (col_idx, ch) in row_str.chars().enumerate() {
            if ch as u32 > 0x2800 {
                let screen_x = area.x + col_idx as u16;
                if screen_x >= area.x + area.width { break; }
                if let Some(cell) = buf.cell_mut(ratatui::layout::Position { x: screen_x, y: screen_y }) {
                    // Over the planet's surface (a glyph in two of its colours)
                    // keep their blend as the background, so the dots
                    // sit on the planet instead of in a black box.
                    {
                        if let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (cell.fg, cell.bg) {
                            let m = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
                            cell.set_bg(Color::Rgb(m(r1, r2), m(g1, g2), m(b1, b2)));
                        }
                    }
                    cell.set_char(ch);
                    cell.set_fg(color);
                }
            }
        }
    }
}

/// Merge multiple braille canvas layers into a single colored paragraph.
/// Layers are ordered lowest to highest priority; when multiple layers have dots
/// in the same cell, their bits are OR'd together and the highest-priority layer's
/// color wins.
fn render_colored_layers(frame: &mut Frame, area: Rect, layers: &[(&BrailleCanvas, Color)]) {
    // Collect rows from each layer up front.
    let layer_rows: Vec<Vec<String>> = layers.iter().map(|(c, _)| c.rows()).collect();

    let row_count = layer_rows.first().map(|r| r.len()).unwrap_or(0);

    let mut lines: Vec<Line> = Vec::with_capacity(row_count);

    for row_idx in 0..row_count {
        // Build a flat list of (char_as_u32, color) for every column in this row.
        let col_count = layer_rows
            .first()
            .and_then(|r| r.get(row_idx))
            .map(|s| s.chars().count())
            .unwrap_or(0);

        // For each terminal cell, compute merged braille bits and winning color.
        let mut cells: Vec<(char, Color)> = Vec::with_capacity(col_count);

        for col_idx in 0..col_count {
            let mut merged_bits: u32 = 0;
            let mut cell_color = Color::Reset;

            for (li, (_, layer_color)) in layers.iter().enumerate() {
                if let Some(row_str) = layer_rows.get(li).and_then(|r| r.get(row_idx)) {
                    if let Some(ch) = row_str.chars().nth(col_idx) {
                        let code = ch as u32;
                        if code >= 0x2800 && code <= 0x28FF {
                            let bits = code - 0x2800;
                            if bits > 0 {
                                merged_bits |= bits;
                                cell_color = *layer_color;
                            }
                        }
                    }
                }
            }

            let out_char = if merged_bits > 0 {
                char::from_u32(0x2800 + merged_bits).unwrap_or('⠀')
            } else {
                ' '
            };
            cells.push((out_char, cell_color));
        }

        // Run-length encode into Spans grouped by color.
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut run_start = 0;
        while run_start < cells.len() {
            let run_color = cells[run_start].1;
            let mut run_end = run_start + 1;
            while run_end < cells.len() && cells[run_end].1 == run_color {
                run_end += 1;
            }
            let text: String = cells[run_start..run_end].iter().map(|(c, _)| *c).collect();
            if run_color == Color::Reset {
                spans.push(Span::raw(text));
            } else {
                spans.push(Span::styled(text, Style::default().fg(run_color)));
            }
            run_start = run_end;
        }

        lines.push(Line::from(spans));
    }

    frame.render_widget(Paragraph::new(lines), area);
}

fn render_pause_overlay(frame: &mut Frame, area: Rect) {
    const W: u16 = 24;
    const H: u16 = 5;
    let x = area.x + area.width.saturating_sub(W) / 2;
    let y = area.y + area.height.saturating_sub(H) / 2;
    let popup = Rect { x, y, width: W, height: H };

    frame.render_widget(Clear, popup);
    frame.render_widget(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Yellow))
            .title(" Paused "),
        popup,
    );

    let inner = Rect { x: x + 1, y: y + 1, width: W - 2, height: H - 2 };
    let lines = vec![
        Line::from(Span::styled(
            "  II  PAUSED  II  ",
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "   [P] to resume  ",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_hud(frame: &mut Frame, area: Rect, world: &World, autopilot: AutopilotMode) {
    // Split HUD: radar on left (~23 cols), stats on right.
    let radar_width = 23u16;
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(radar_width),
            Constraint::Min(20),
        ])
        .split(area);

    render_radar_panel(frame, chunks[0], world);
    render_stats_panel(frame, chunks[1], world, autopilot);
}

fn render_radar_panel(frame: &mut Frame, area: Rect, world: &World) {
    let rows = render_radar(world);
    let lines: Vec<Line> = rows.into_iter().map(|s| Line::from(s)).collect();
    let block = Block::default().borders(Borders::ALL).title(" Radar ");
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_stats_panel(frame: &mut Frame, area: Rect, world: &World, autopilot: AutopilotMode) {
    let p = &world.player;
    let speed = p.vel.mag2().sqrt();
    let shields_pct = if p.maxshields > 0.0 {
        (p.shields / p.maxshields).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let throttle_pct = (p.throttle / 10.0).clamp(0.0, 1.0);

    let bar_width = (area.width.saturating_sub(20)).max(8) as usize;

    let mut lines: Vec<Line> = vec![
        // Row 0: shields bar
        bar_line("Shields", shields_pct, bar_width, Color::Green),
        // Row 1: throttle bar
        bar_line("Throttle", throttle_pct, bar_width, Color::Cyan),
        // Row 2: speed + position
        Line::from(format!(
            " Spd:{:.3}  Pos:({:.1},{:.1},{:.1})",
            speed, p.pos.x, p.pos.y, p.pos.z
        )),
        // Row 3: score + weapon
        Line::from(format!(
            " Score:{}  Wpn:{}",
            p.score,
            weapon_name(world),
        )),
    ];

    // Hold and cargo status.
    if world.full_stop || !world.cargo.is_empty() {
        let mut spans = Vec::new();
        if world.full_stop {
            spans.push(Span::styled(
                " [HOLD]",
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            ));
        }
        if !world.cargo.is_empty() {
            spans.push(Span::styled(
                format!(" Cargo: {}", world.cargo),
                Style::default().fg(Color::LightBlue),
            ));
        }
        lines.push(Line::from(spans));
    }

    // Row 4: locked target info.
    if let Some(t_idx) = world.lock.target {
        if let Some(t) = world.targets.get(t_idx) {
            if t.age > 0.0 {
                let dist = (t.pos - p.pos).mag2().sqrt();
                let friendly_tag = if t.friendly { "[ally]" } else { "[enemy]" };
                lines.push(Line::from(format!(
                    " Target: {} {:.2}u {}",
                    t.name, dist, friendly_tag
                )));
            }
        }
    }

    // Row 5: waypoint arrow + distance.
    let wp_idx = p.waypoint;
    if wp_idx < world.nwaypoints {
        let wp_pos = world.waypoints[wp_idx].pos;
        let dist = (wp_pos - p.pos).mag2().sqrt();
        let arrow = waypoint_arrow(p.view, p.up, p.right, wp_pos - p.pos);
        lines.push(Line::from(format!(" WP#{} {} {:.2}u", wp_idx, arrow, dist)));
    }

    // Autopilot status row.
    if let Some(planet_idx) = autopilot.planet() {
        let (planet_name, altitude_km, target_km) = world.planets.get(planet_idx)
            .map(|pl| {
                let r = (p.pos - pl.pos).mag2().sqrt();
                let target = crate::autopilot::standard_orbit_radius(world, planet_idx);
                (pl.name.as_str(), (r - pl.radius) * KM_TO_UNITS1, (target - pl.radius) * KM_TO_UNITS1)
            })
            .unwrap_or(("?", 0.0, 0.0));
        let (phase, key) = if matches!(autopilot, AutopilotMode::Leave { .. }) {
            ("Breaking orbit", "G for the helm")
        } else if (altitude_km - target_km).abs() < 0.05 * target_km.max(1.0) {
            ("Standard orbit", "G to break orbit")
        } else {
            ("Entering orbit", "G to break orbit")
        };
        lines.push(Line::from(Span::styled(
            format!(" [AUTOPILOT]  {}: {}, altitude {:.0} km  ({})", phase, planet_name, altitude_km, key),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )));
    }

    // Remaining rows: mission message (all lines) or split key hint.
    if !world.message.text.is_empty() {
        for msg_line in world.message.text.lines() {
            lines.push(Line::from(format!(" {}", msg_line)));
        }
    } else {
        let indent = " ".repeat(1 + world.mission_file.len() + 2);
        lines.push(Line::from(format!(
            " {}  [WASD/IJKL fly  H hold  SPC fire  U lock  Y cycle  F weapon  X warp]",
            world.mission_file
        )));
        lines.push(Line::from(format!(
            "{}[G orbit  C cam  T texture  R surface  B constellations  N names  M msg  Q quit]",
            indent
        )));
    }

    let block = Block::default().borders(Borders::ALL).title(" HUD ");
    frame.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
}

/// Overlay planet/target names on the 3D viewport using projected positions.
fn render_3d_name_overlays(frame: &mut Frame, area: Rect, world: &World, camera: &Camera) {
    // Planets: cyan labels.
    for planet in &world.planets {
        if planet.hidden || planet.radius <= 0.0 {
            continue;
        }
        if let Some((dx, dy)) = camera.project_point(planet.pos) {
            let cell_x = area.x + (dx / 2) as u16 + 1;
            let cell_y = area.y + (dy / 4) as u16;
            let w = planet.name.len() as u16;
            if cell_y < area.y + area.height && cell_x + w <= area.x + area.width {
                let r = Rect { x: cell_x, y: cell_y, width: w, height: 1 };
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        planet.name.clone(),
                        Style::default().fg(Color::Cyan),
                    )),
                    r,
                );
            }
        }
    }

    // Active targets: red (enemy) or green (friendly).
    for target in &world.targets {
        if target.age <= 0.0 || target.hidden {
            continue;
        }
        if let Some((dx, dy)) = camera.project_point(target.pos) {
            let cell_x = area.x + (dx / 2) as u16 + 1;
            let cell_y = area.y + (dy / 4) as u16;
            let w = target.name.len() as u16;
            if cell_y < area.y + area.height && cell_x + w <= area.x + area.width {
                let color = if target.friendly { Color::Green } else { Color::Red };
                let r = Rect { x: cell_x, y: cell_y, width: w, height: 1 };
                frame.render_widget(
                    Paragraph::new(Span::styled(
                        target.name.clone(),
                        Style::default().fg(color),
                    )),
                    r,
                );
            }
        }
    }
}

fn render_console_overlay(frame: &mut Frame, area: Rect, world: &World) {
    let lines = active_lines(world);
    if lines.is_empty() {
        return;
    }
    let h = lines.len() as u16;
    let overlay = Rect {
        x: area.x + 1,
        y: area.y + area.height.saturating_sub(h + 1),
        width: area.width.saturating_sub(2),
        height: h,
    };
    let rlines: Vec<Line> = lines
        .iter()
        .map(|l| Line::from(Span::styled(l.to_string(), Style::default().fg(Color::Green))))
        .collect();
    frame.render_widget(Paragraph::new(rlines), overlay);
}

// ─── Helpers ──────────────────────────────────────────────────────────────────

fn bar_line(label: &str, frac: f64, width: usize, color: Color) -> Line<'static> {
    let filled = (frac * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    let bar: String = "█".repeat(filled) + &"░".repeat(empty);
    let pct = (frac * 100.0) as u32;
    Line::from(vec![
        Span::raw(format!(" {:<8} ", label)),
        Span::styled(bar, Style::default().fg(color)),
        Span::raw(format!(" {:3}%", pct)),
    ])
}

fn weapon_name(world: &World) -> &str {
    let wep = world.player.weapon;
    if wep < world.weapons.len() {
        &world.weapons[wep].name
    } else {
        "?"
    }
}

/// 8-direction compass arrow toward a world-space offset from the player.
fn waypoint_arrow(view: crate::math::Vec3, up: crate::math::Vec3, right: crate::math::Vec3, delta: crate::math::Vec3) -> &'static str {
    if delta.mag2() < 1e-10 { return "·"; }
    let d = delta.normalize();
    let fwd = view.dot(d);
    let r = right.dot(d);
    let u = up.dot(d);

    // Project onto up/right plane for compass bearing; use fwd for front/back bias.
    let angle = u.atan2(r).to_degrees();
    // Bias: if mostly forward, up arrow; if mostly back, down arrow.
    if fwd > 0.7 {
        "↑"
    } else if fwd < -0.7 {
        "↓"
    } else {
        match (((angle + 360.0 + 22.5) % 360.0) / 45.0) as u32 {
            0 => "→",
            1 => "↗",
            2 => "↑",
            3 => "↖",
            4 => "←",
            5 => "↙",
            6 => "↓",
            7 => "↘",
            _ => "→",
        }
    }
}

#[cfg(test)]
mod speed {
    use super::*;

    /// Earth from close by, filling most of a full-screen window, in every
    /// surface style: cargo test --release frame_speed -- --ignored --nocapture
    #[test]
    #[ignore]
    fn frame_speed() {
        let mut world = World::new();
        crate::physics::init_player(&mut world);
        crate::planet_data::reset_planets(&mut world);
        let textures = crate::renderer::texture::load_all_textures(std::path::Path::new("maps"));
        let stars = crate::renderer::stars::all_stars();
        let (pos, radius) = world.planets.iter().find(|p| p.name == "Earth").map(|p| (p.pos, p.radius)).unwrap();
        world.player.pos = pos - Vec3::new(1.6 * radius, 0.0, 0.0);
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(284, 70)).unwrap();
        for _ in 0..TextureMode::ALL.len() {
            let m = cycle_texture_mode();
            let t = std::time::Instant::now();
            for _ in 0..10 {
                term.draw(|f| render(f, &world, &stars, false, false, false, false, true, &textures,
                                     false, OrbitShot::Above, AutopilotMode::Off, false)).unwrap();
            }
            eprintln!("{:40} {:?} a frame", m.name(), t.elapsed() / 10);
        }
    }
}
