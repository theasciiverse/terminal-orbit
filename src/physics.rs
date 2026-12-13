use crate::constants::*;
use crate::math::{rotate_about, Vec3};
use crate::types::*;

/// Compute gravity delta-v for one timestep at `pos`.
/// Port of Gravity() from orbit.c: planets farther than 200 units are ignored.
pub fn gravity(planets: &[Planet], pos: Vec3) -> Vec3 {
    let mut deltav = Vec3::default();
    for p in planets {
        let dp = p.pos - pos;
        let mut rr = dp.mag2();
        if rr > 200.0 * 200.0 {
            continue;
        }
        if rr < RMIN {
            rr = RMIN;
        }
        let r = rr.sqrt();
        let dv = G * p.mass / rr;
        deltav = deltav + dp * (dv / r);
    }
    deltav
}

/// Move the player one timestep. Port of MovePlayer() from player.c.
/// Skips: ViewLock, planet-crater handling, network sync.
pub fn move_player(world: &mut World) {
    let dt = world.delta_t;
    let theta = THETA * dt;
    let mut deltav = Vec3::default();

    let was_still = world.player.still;
    world.player.still = true;

    if world.player.move_left > 0.0 {
        let v = rotate_about(world.player.view, world.player.up, -theta * world.player.move_left);
        world.player.view = v.normalize();
        world.player.right = world.player.up.cross(world.player.view).normalize();
        world.player.still = false;
    }

    if world.player.move_right > 0.0 {
        let v = rotate_about(world.player.view, world.player.up, theta * world.player.move_right);
        world.player.view = v.normalize();
        world.player.right = world.player.up.cross(world.player.view).normalize();
        world.player.still = false;
    }

    if world.player.move_up > 0.0 {
        let v = rotate_about(world.player.view, world.player.right, theta * world.player.move_up);
        world.player.view = v.normalize();
        world.player.up = world.player.view.cross(world.player.right).normalize();
        world.player.still = false;
    }

    if world.player.move_down > 0.0 {
        let v = rotate_about(world.player.view, world.player.right, -theta * world.player.move_down);
        world.player.view = v.normalize();
        world.player.up = world.player.view.cross(world.player.right).normalize();
        world.player.still = false;
    }

    if world.player.move_pitchright > 0.0 {
        let v = rotate_about(world.player.up, world.player.view, -theta * world.player.move_pitchright);
        world.player.up = v.normalize();
        world.player.right = world.player.up.cross(world.player.view).normalize();
        world.player.still = false;
    }

    if world.player.move_pitchleft > 0.0 {
        let v = rotate_about(world.player.up, world.player.view, theta * world.player.move_pitchleft);
        world.player.up = v.normalize();
        world.player.right = world.player.up.cross(world.player.view).normalize();
        world.player.still = false;
    }

    if world.player.move_forward > 0.0 {
        match world.player.flight_model {
            FlightModel::Newtonian => {
                let scale = if world.warpspeed {
                    100.0 * world.player.move_forward * DELTAV * dt
                } else {
                    world.player.move_forward * DELTAV * dt
                };
                deltav = deltav + world.player.view * scale;
            }
            FlightModel::Arcade => {
                let inc = if world.warpspeed {
                    10.0 * world.player.move_forward * DELTAV * dt
                } else {
                    world.player.move_forward * DELTAV * dt
                };
                world.player.throttle = (world.player.throttle + inc).min(MAX_WARP_THROTTLE);
            }
        }
        world.player.still = false;
    }

    if world.player.move_backward > 0.0 {
        match world.player.flight_model {
            FlightModel::Newtonian => {
                let scale = if world.warpspeed {
                    -100.0 * world.player.move_backward * DELTAV * dt
                } else {
                    -world.player.move_backward * DELTAV * dt
                };
                deltav = deltav + world.player.view * scale;
            }
            FlightModel::Arcade => {
                let dec = if world.warpspeed {
                    10.0 * world.player.move_backward * DELTAV * dt
                } else {
                    world.player.move_backward * DELTAV * dt
                };
                world.player.throttle = (world.player.throttle - dec).max(0.0);
            }
        }
        world.player.still = false;
    }

    // Station-keeping (H) holds the ship dead still until thrust is applied,
    // like the original's fullstop key; StopNear docking needs zero velocity.
    if world.player.move_forward > 0.0 || world.player.move_backward > 0.0 {
        world.full_stop = false;
    }

    match world.player.flight_model {
        FlightModel::Newtonian => {
            world.player.vel = world.player.vel + deltav;
            if world.gravity {
                let grav = gravity(&world.planets, world.player.pos);
                world.player.vel = world.player.vel + grav;
            }
        }
        FlightModel::Arcade => {
            world.player.vel = world.player.view * world.player.throttle;
        }
    }

    if world.full_stop {
        world.player.vel = Vec3::default();
        world.player.throttle = 0.0;
    }

    world.player.pos = world.player.pos + world.player.vel * dt;

    // Regenerate shields
    world.player.shields = (world.player.shields + dt * SHIELD_REGEN).min(world.player.maxshields);
    world.player.msl_idle += dt;

    let _ = was_still; // used by network code: skip for now
}

/// Move a single target one timestep. Port of MoveTarget() from target.c.
/// Skips: planet-crater check, network-only gravity path.
pub fn move_target(world: &mut World, t: usize) {
    let dt = world.delta_t;
    let theta = THETA * dt;
    let mut deltav = Vec3::default();

    if world.targets[t].move_left > 0.0 {
        let v = rotate_about(world.targets[t].view, world.targets[t].up,
                              -theta * world.targets[t].move_left);
        world.targets[t].view = v.normalize();
        world.targets[t].right = world.targets[t].up.cross(world.targets[t].view).normalize();
    }

    if world.targets[t].move_right > 0.0 {
        let v = rotate_about(world.targets[t].view, world.targets[t].up,
                              theta * world.targets[t].move_right);
        world.targets[t].view = v.normalize();
        world.targets[t].right = world.targets[t].up.cross(world.targets[t].view).normalize();
    }

    if world.targets[t].move_up > 0.0 {
        let v = rotate_about(world.targets[t].view, world.targets[t].right,
                              theta * world.targets[t].move_up);
        world.targets[t].view = v.normalize();
        world.targets[t].up = world.targets[t].view.cross(world.targets[t].right).normalize();
    }

    if world.targets[t].move_down > 0.0 {
        let v = rotate_about(world.targets[t].view, world.targets[t].right,
                              -theta * world.targets[t].move_down);
        world.targets[t].view = v.normalize();
        world.targets[t].up = world.targets[t].view.cross(world.targets[t].right).normalize();
    }

    if world.targets[t].move_pitchright > 0.0 {
        let v = rotate_about(world.targets[t].up, world.targets[t].view,
                              -theta * world.targets[t].move_pitchright);
        world.targets[t].up = v.normalize();
        world.targets[t].right = world.targets[t].up.cross(world.targets[t].view).normalize();
    }

    if world.targets[t].move_pitchleft > 0.0 {
        let v = rotate_about(world.targets[t].up, world.targets[t].view,
                              theta * world.targets[t].move_pitchleft);
        world.targets[t].up = v.normalize();
        world.targets[t].right = world.targets[t].up.cross(world.targets[t].view).normalize();
    }

    if world.targets[t].move_forward > 0.0 {
        let v = world.targets[t].view * (world.targets[t].move_forward * DELTAV * dt);
        deltav = deltav + v;
    }

    if world.targets[t].move_backward > 0.0 {
        let v = world.targets[t].view * (-world.targets[t].move_backward * DELTAV * dt);
        deltav = deltav + v;
    }

    world.targets[t].vel = world.targets[t].vel + deltav;
    world.targets[t].pos = world.targets[t].pos + world.targets[t].vel * dt;

    // Reset all move flags (single-player: all flags cleared each frame)
    world.targets[t].move_forward = 0.0;
    world.targets[t].move_backward = 0.0;
    world.targets[t].move_up = 0.0;
    world.targets[t].move_down = 0.0;
    world.targets[t].move_pitchleft = 0.0;
    world.targets[t].move_pitchright = 0.0;
    world.targets[t].move_left = 0.0;
    world.targets[t].move_right = 0.0;

    // Regenerate shields
    let regen = world.targets[t].shieldregen;
    let max = world.targets[t].maxshields;
    world.targets[t].shields = (world.targets[t].shields + regen * dt).min(max);
}

/// Move all active targets. Port of MoveTargets() from target.c.
pub fn move_targets(world: &mut World) {
    let player_pos = world.player.pos;
    for t in 0..NTARGETS {
        if world.targets[t].age > 0.0 {
            let diff = world.targets[t].pos - player_pos;
            world.targets[t].range2 = diff.mag2();

            if !world.targets[t].hidden {
                let dt = world.delta_t;
                world.targets[t].age += dt;
                world.targets[t].msl_idle += dt;

                // Route traffic keeps flying when the player is far away;
                // otherwise it would coast forever past its stop.
                let on_route = matches!(world.targets[t].strategy,
                    Strategy::Ferry | Strategy::Convoy);
                if on_route || world.targets[t].range2 < TARG_MAXRANGE2 {
                    crate::ai::think_target(t, world);
                }

                move_target(world, t);
            }
        }
    }
}


/// Advance planetary orbits. Port of MovePlanets() from planet.c.
pub fn move_planets(world: &mut World) {
    let dt = world.delta_t;
    for p in 1..NPLANETS {
        world.planets[p].theta -= world.planets[p].angvel * dt * world.compression
            * std::f64::consts::PI / 180.0;
        if world.planets[p].theta < 0.0 {
            world.planets[p].theta += 2.0 * std::f64::consts::PI;
        }
    }
    position_planets(world);
}

/// Recompute planet Cartesian positions from orbital angles.
/// Port of PositionPlanets() from planet.c.
pub fn position_planets(world: &mut World) {
    // First pass: position all non-moons
    for p in 0..NPLANETS {
        let th = world.planets[p].theta;
        let dist = world.planets[p].dist;
        world.planets[p].pos = Vec3::new(dist * th.sin(), dist * th.cos(), 0.0);
    }

    // Second pass: offset moons relative to their primary (with oblicity rotation)
    for p in 0..NPLANETS {
        if world.planets[p].is_moon {
            let pr = world.planets[p].primary;
            let primary_pos = world.planets[pr].pos;
            let oblicity_rad = -world.planets[pr].oblicity * std::f64::consts::PI / 180.0;
            let axis = Vec3::new(1.0, 0.0, 0.0);
            let rotated = rotate_about(world.planets[p].pos, axis, oblicity_rad);
            world.planets[p].pos = rotated + primary_pos;
        }
    }
}

/// The first planet the straight path from `a` to `b` enters (or starts in),
/// with the point where it enters.
fn first_planet_on_path(a: Vec3, b: Vec3, planets: &[Planet]) -> Option<(usize, Vec3)> {
    let d = b - a;
    let len2 = d.mag2();
    let mut best: Option<(f64, usize)> = None;
    for (i, p) in planets.iter().enumerate() {
        if p.hidden || p.radius <= 0.0 { continue; }
        let oc = a - p.pos;
        let c = oc.mag2() - p.radius * p.radius;
        let t = if c <= 0.0 {
            0.0 // already inside at the start of the step
        } else if len2 < 1e-18 {
            continue;
        } else {
            // |a + t d - centre|^2 = r^2, smallest t in [0, 1]
            let bq = oc.dot(d);
            let disc = bq * bq - len2 * c;
            if disc < 0.0 { continue; }
            let t = (-bq - disc.sqrt()) / len2;
            if !(0.0..=1.0).contains(&t) { continue; }
            t
        };
        if best.map_or(true, |(bt, _)| t < bt) {
            best = Some((t, i));
        }
    }
    best.map(|(t, i)| (i, a + d * t))
}

/// Back to the start beside Earth, as player.c's InitPlayer: two Earth radii
/// out along -X, level, nose to +X, still, full shields.  A mission with a
/// `Player { }` line moves the ship on from here when it loads.
pub fn init_player(world: &mut World) {
    let earth = world.planets.iter().position(|p| p.name == "Earth").unwrap_or(3.min(world.planets.len().saturating_sub(1)));
    if let Some(e) = world.planets.get(earth) {
        world.player.pos = e.pos - Vec3::new(2.0 * e.radius, 0.0, 0.0);
    }
    world.player.up = Vec3::new(0.0, 0.0, 1.0);
    world.player.view = Vec3::new(1.0, 0.0, 0.0);
    world.player.right = world.player.up.cross(world.player.view).normalize();
    world.player.vel = Vec3::zero();
    world.player.throttle = 0.0;
    world.player.shields = 100.0;
    world.player.maxshields = 100.0;
}

/// See if the player cratered on a planet, as player.c does after moving:
/// an explosion just above the surface, the bad news, and the mission
/// starts over.  Returns true when it happened.  God mode (not vulnerable)
/// lets the ship pass through, as in the original.
///
/// The whole step from `from` to the new position is checked, not just where
/// it ends, so a fast ship (warp) cannot jump through a planet in one frame.
pub fn check_cratered(world: &mut World, from: Vec3) -> bool {
    if !world.vulnerable || world.pending_mission.is_some() {
        return false;
    }
    let to = world.player.pos;
    let Some((p, hit)) = first_planet_on_path(from, to, &world.planets) else {
        return false;
    };
    let planet_pos = world.planets[p].pos;
    let radius = world.planets[p].radius;
    let mut out = hit - planet_pos;
    if out.mag2() < 1e-12 {
        out = Vec3::new(1.0, 0.0, 0.0);
    }
    let at = planet_pos + out.normalize() * (radius * 1.05);
    crate::combat::explosions::spawn_boom(world, at, 1.0);

    init_player(world);
    world.pending_mission = Some(world.mission_file.clone());
    world.message.text = format!("You hit {} and died! Restarting mission.", world.planets[p].name);
    world.message.age = 0.0;
    true
}

#[cfg(test)]
mod crater_tests {
    use super::*;

    fn world_inside_earth(vulnerable: bool) -> World {
        let mut w = World::new();
        crate::planet_data::init_weapons(&mut w);
        crate::planet_data::reset_planets(&mut w);
        let earth = w.planets.iter().position(|p| p.name == "Earth").unwrap();
        w.player.pos = w.planets[earth].pos + Vec3::new(w.planets[earth].radius * 0.5, 0.0, 0.0);
        w.vulnerable = vulnerable;
        w.mission_file = "train01.msn".to_string();
        w
    }

    #[test]
    fn flying_into_a_planet_restarts_the_mission() {
        let mut w = world_inside_earth(true);
        let here = w.player.pos;
        assert!(check_cratered(&mut w, here));
        assert_eq!(w.pending_mission.as_deref(), Some("train01.msn"));
        assert!(w.message.text.contains("You hit Earth and died!"));
        // Back beside Earth, outside it, so the restart cannot loop.
        assert!(crate::combat::missile::inside_planet(w.player.pos, &w.planets).is_none());
        // Only once, not again every frame until the mission reloads.
        let here = w.player.pos;
        assert!(!check_cratered(&mut w, here));
    }

    #[test]
    fn god_mode_flies_through() {
        let mut w = world_inside_earth(false);
        let here = w.player.pos;
        assert!(!check_cratered(&mut w, here));
        assert!(w.pending_mission.is_none());
    }

    #[test]
    fn a_fast_step_cannot_jump_through_a_planet() {
        let mut w = world_inside_earth(true);
        let earth = w.planets.iter().position(|p| p.name == "Earth").unwrap();
        let (c, r) = (w.planets[earth].pos, w.planets[earth].radius);
        // From one side of Earth to the other in a single step.
        let from = c - Vec3::new(3.0 * r, 0.0, 0.0);
        w.player.pos = c + Vec3::new(3.0 * r, 0.0, 0.0);
        assert!(check_cratered(&mut w, from));
        assert!(w.message.text.contains("Earth"));
    }

    #[test]
    fn passing_beside_a_planet_is_safe() {
        let mut w = world_inside_earth(true);
        let earth = w.planets.iter().position(|p| p.name == "Earth").unwrap();
        let (c, r) = (w.planets[earth].pos, w.planets[earth].radius);
        let from = c + Vec3::new(-3.0 * r, 1.5 * r, 0.0);
        w.player.pos = c + Vec3::new(3.0 * r, 1.5 * r, 0.0);
        assert!(!check_cratered(&mut w, from));
    }
}
