//! The others in this player's game, and this player for the others.
//!
//! Twenty times a second the player's own state is read from the title and
//! handed to the session ([`victory_online::set_local`]). Each of the others
//! ([`victory_online::views`]) gets a stand-in here: a person of their model
//! and outfit, made by the layer, whom nothing can hurt and who minds
//! nothing around them.
//!
//! - On foot the stand-in is walked: the title's own "go straight to this
//!   point" task, towards a point well ahead of them on their way, at the
//!   pace of their speed (faster while it is behind), and to where they
//!   stand, facing as they face, once they stop. Much too far off, they are
//!   put where they should be. [`Tune`] holds the numbers, which a file can
//!   change while the game runs.
//! - In a vehicle they drive, the layer asks the title for one of that
//!   model, seats the stand-in in it and steers it by its speed: their
//!   speed, plus a pull towards where it should be.
//! - Riding in someone's vehicle, the stand-in is seated in that vehicle
//!   here, if it is here: the player's own, or another stand-in's.
//!
//! What is not carried over: shots and harm, what each player's own traffic
//! and people do, missions. Each game stays its own world with the others
//! walking and driving through it.
//!
//! The "go straight" command (+0x44c5be0) takes, after the person, a record
//! of 0x50 bytes in ten cells, read by +0x44e7260: the point (four floats),
//! the pace at +0x10 (1 walk, 2 run, 3 sprint), a time limit in ms at +0x14
//! (-1: none; 0 or less is refused), a flag at +0x18, a distance at +0x1c,
//! the heading to end with at +0x20 (radians; 40000: any), an entity to face
//! at +0x24 and a point to face at +0x40 (both zero: neither).
//!
//! Angles are radians throughout, as the title's script commands give and
//! take them (its heading is `atan2` of the entity's matrix, moved into
//! 0..2 pi: +0x2084fa0).

use std::sync::Mutex;

use victory_online::{Gait, PlayerState, VehicleState, View, flag};

use super::engine::{self, ModelHold};
use super::native::{Args, Entity, Native, call, entity_of, float_of, vector_of};
use super::script_id;

/// How often the player's own state is read.
const SAMPLE_EVERY_MS: f64 = 33.0;
/// How long a model may take to load, and a vehicle to appear.
const MODEL_WAIT_MS: f64 = 15_000.0;
const CAR_WAIT_MS: f64 = 8_000.0;
/// How long after a failure the layer tries again.
const RETRY_MS: f64 = 5_000.0;
/// The heading that means "any" to the title's walk.
const ANY_HEADING: f32 = 40_000.0;
/// A stand-in that faces this far off where it should is turned (radians).
const TURN: f32 = 0.2;

/// How the stand-ins are moved. Each of these can be changed while the game
/// runs: `name=value` lines in the file named with [`set_tune_file`] (the
/// layer: `online-tune.txt` in the xmem checkout's `local/`; the app: beside
/// it), read again when it changes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tune {
    /// A moving player's stand-in is sent to a point this many seconds of
    /// their speed ahead of them, and at least `lead_min_m` metres: far
    /// enough that it never arrives, and stops, while they still move.
    lead_s: f32,
    lead_min_m: f32,
    /// A walk is not told again sooner than this (ms), nor before its
    /// point moved `retell_m` metres or its pace changed.
    every_ms: f32,
    retell_m: f32,
    /// How fast the title's people go at the paces 1 (walk), 2 (run) and 3
    /// (sprint), in m/s: the pace told is the one that goes with the
    /// player's own speed.
    walk_ms: f32,
    run_ms: f32,
    sprint_ms: f32,
    /// Paces added per metre a stand-in is behind (taken off, when ahead).
    catch_up: f32,
    /// On foot: farther than this from where they should be, a stand-in is
    /// put there instead of walked. The same for a vehicle.
    warp_m: f32,
    car_warp_m: f32,
    /// How hard a vehicle is pulled towards where it should be, per second.
    car_pull: f32,
}

impl Tune {
    const DEFAULT: Tune = Tune {
        lead_s: 2.0,
        lead_min_m: 4.0,
        every_ms: 500.0,
        retell_m: 1.5,
        walk_ms: 1.75,
        run_ms: 4.2,
        sprint_ms: 7.0,
        catch_up: 0.35,
        warp_m: 15.0,
        car_warp_m: 12.0,
        car_pull: 4.0,
    };

    /// `text`'s `name=value` lines over these values; what is not a known
    /// name with a number is left out.
    fn with(mut self, text: &str) -> Tune {
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let Ok(value) = value.trim().parse::<f32>() else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            match name.trim() {
                "lead_s" => self.lead_s = value,
                "lead_min_m" => self.lead_min_m = value,
                "every_ms" => self.every_ms = value,
                "retell_m" => self.retell_m = value,
                "walk_ms" => self.walk_ms = value,
                "run_ms" => self.run_ms = value,
                "sprint_ms" => self.sprint_ms = value,
                "catch_up" => self.catch_up = value,
                "warp_m" => self.warp_m = value,
                "car_warp_m" => self.car_warp_m = value,
                "car_pull" => self.car_pull = value,
                _ => {}
            }
        }
        self
    }

    /// The pace that goes with `speed` (m/s): 1, 2 and 3 at the speeds of a
    /// walk, a run and a sprint, and in between in between.
    fn pace(&self, speed: f32) -> f32 {
        let marks = [(0.0, 0.0), (self.walk_ms, 1.0), (self.run_ms, 2.0), (self.sprint_ms, 3.0)];
        for pair in marks.windows(2) {
            let ((s0, p0), (s1, p1)) = (pair[0], pair[1]);
            if speed <= s1 && s1 > s0 {
                return p0 + (p1 - p0) * ((speed - s0) / (s1 - s0)).max(0.0);
            }
        }
        3.0
    }
}

type Vec3 = [f32; 3];

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(v: Vec3) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn far(a: Vec3, b: Vec3) -> f32 {
    length(sub(a, b))
}

/// Between two headings (radians, as the title counts them), the short
/// way: how far apart.
fn turn(a: f32, b: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    ((b - a + 3.0 * PI).rem_euclid(TAU) - PI).abs()
}

/// Where a walk is sent, at which pace, to end facing where.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Walk {
    to: Vec3,
    pace: f32,
    heading: f32,
}

/// The walk for a player in `state` whose stand-in is at `here`; `None` when
/// it stands where it should, facing as it should (`facing`: its heading).
///
/// While the player moves, the stand-in is sent well ahead of them along
/// their way, at the pace of their speed, a little faster if it is behind
/// and slower if ahead: it keeps going as they do. (Sent only as far as
/// where they are, it arrives, stops, falls behind and has to sprint.)
fn walk_for(state: &PlayerState, here: Vec3, facing: f32, tune: &Tune) -> Option<Walk> {
    let speed = state.velocity[0].hypot(state.velocity[1]);
    if state.gait != Gait::Still || speed > 0.5 {
        // Their way: as they move, or as they face while they start.
        let way = if speed > 0.5 {
            [state.velocity[0] / speed, state.velocity[1] / speed]
        } else {
            [-state.heading.sin(), state.heading.cos()]
        };
        let lead = (speed * tune.lead_s).max(tune.lead_min_m);
        let to = [
            state.position[0] + way[0] * lead,
            state.position[1] + way[1] * lead,
            state.position[2],
        ];
        // How far back along their way the stand-in is.
        let behind = (state.position[0] - here[0]) * way[0] + (state.position[1] - here[1]) * way[1];
        let base = tune.pace(speed.max(0.5 * tune.walk_ms));
        let pace = (base + (behind * tune.catch_up).clamp(-0.6, 1.2)).clamp(0.5, 3.0);
        return Some(Walk {
            to,
            // In quarter paces: a walk is not told again for less.
            pace: (pace * 4.0).round() / 4.0,
            heading: ANY_HEADING,
        });
    }
    let off = far(here, state.position);
    (off > 0.35 || turn(facing, state.heading) > TURN).then_some(Walk {
        to: state.position,
        pace: if off > 3.0 { 2.0 } else { 1.0 },
        heading: state.heading,
    })
}

/// Whether `next` differs enough from the walk last told to tell it again.
fn worth_telling(last: Option<&Walk>, next: &Walk, tune: &Tune) -> bool {
    let Some(last) = last else { return true };
    let moving = next.heading == ANY_HEADING;
    far(last.to, next.to) > if moving { tune.retell_m } else { 0.25 }
        || (last.pace - next.pace).abs() >= 0.25
        || (last.heading == ANY_HEADING) != moving
        || (!moving && turn(last.heading, next.heading) > TURN)
}

/// Whether a walk changes kind: from going to stopping, or back. That is
/// told at once.
fn changes_kind(last: Option<&Walk>, next: &Walk) -> bool {
    last.is_some_and(|l| (l.heading == ANY_HEADING) != (next.heading == ANY_HEADING))
}

/// The speed that takes a vehicle at `here` to where `want` says, while it
/// moves as `want` says.
fn steer(want: &VehicleState, here: Vec3, tune: &Tune) -> Vec3 {
    let off = sub(want.position, here);
    [
        want.velocity[0] + off[0] * tune.car_pull,
        want.velocity[1] + off[1] * tune.car_pull,
        want.velocity[2] + off[2] * tune.car_pull,
    ]
}

/// The ten cells of the title's "go straight" record.
fn walk_cells(walk: &Walk) -> [u64; 10] {
    let mut record = [0u8; 0x50];
    for (i, c) in walk.to.iter().enumerate() {
        record[4 * i..4 * i + 4].copy_from_slice(&c.to_le_bytes());
    }
    record[0x10..0x14].copy_from_slice(&walk.pace.to_le_bytes());
    record[0x14..0x18].copy_from_slice(&(-1i32).to_le_bytes());
    record[0x1c..0x20].copy_from_slice(&0.5f32.to_le_bytes());
    record[0x20..0x24].copy_from_slice(&walk.heading.to_le_bytes());
    let mut cells = [0u64; 10];
    for (cell, bytes) in cells.iter_mut().zip(record.chunks_exact(8)) {
        *cell = u64::from_le_bytes(bytes.try_into().expect("8 bytes"));
    }
    cells
}

unsafe fn asks(native: Native, entity: Entity) -> bool {
    // SAFETY: as this function's caller's.
    unsafe { call(native, Args::new().entity(entity)) }.is_some_and(|r| r[0] as u8 != 0)
}

unsafe fn exists(entity: Entity) -> bool {
    // SAFETY: as this function's caller's.
    unsafe { asks(Native::DoesEntityExist, entity) }
}

unsafe fn coords(entity: Entity) -> Option<Vec3> {
    // SAFETY: as this function's caller's.
    let r = unsafe { call(Native::GetEntityCoords, Args::new().entity(entity).flag(false)) }?;
    Some(vector_of(r)).filter(|v| v.iter().all(|c| c.is_finite()))
}

unsafe fn heading(entity: Entity) -> Option<f32> {
    // SAFETY: as this function's caller's.
    let r = unsafe { call(Native::GetEntityHeading, Args::new().entity(entity)) }?;
    Some(float_of(r)).filter(|h| h.is_finite())
}

unsafe fn model(entity: Entity) -> u64 {
    // SAFETY: as this function's caller's.
    unsafe { call(Native::GetEntityModel, Args::new().entity(entity)) }.map_or(0, |r| r[0])
}

unsafe fn vehicle_of(ped: Entity) -> Option<Entity> {
    // SAFETY: as this function's caller's.
    unsafe { call(Native::GetVehiclePedIsUsing, Args::new().entity(ped).flag(false)) }
        .and_then(entity_of)
}

/// Puts an entity at `at`, facing `heading`.
unsafe fn place(entity: Entity, at: Vec3, heading: f32) {
    // SAFETY: as this function's caller's.
    unsafe {
        call(
            Native::SetEntityCoordsNoOffset,
            Args::new()
                .entity(entity)
                .vector(at)
                .flag(false)
                .flag(false)
                .flag(false)
                .float(0.0),
        );
        call(Native::SetEntityHeading, Args::new().entity(entity).float(heading));
    }
}

/// What nothing may hurt or carry off: a stand-in, or its vehicle.
unsafe fn keep(entity: Entity) {
    // SAFETY: as this function's caller's.
    unsafe {
        call(
            Native::SetEntityAsMissionEntity,
            Args::new().entity(entity).flag(true).flag(true),
        );
        call(Native::SetEntityInvincible, Args::new().entity(entity).flag(true));
    }
}

/// A stand-in's vehicle.
#[derive(Debug)]
enum Car {
    None,
    /// Its model is being loaded.
    Loading { model: u64, since: f64 },
    /// The title was asked for it; it is looked for among the vehicles
    /// that were not there `before`.
    Asked {
        model: u64,
        since: f64,
        at: Vec3,
        before: Vec<usize>,
    },
    Here { model: u64, entity: usize, id: Entity },
    Failed { model: u64, until: f64 },
}

#[derive(Debug)]
enum Stage {
    /// Nothing made yet.
    None,
    /// The person's model is being loaded.
    Loading { number: u32, since: f64 },
    Here { ped: usize, id: Entity },
    Failed { until: f64 },
}

/// One of the others, as this game shows them.
struct Avatar {
    player: u8,
    name: String,
    model: u64,
    hold: ModelHold,
    stage: Stage,
    car: Car,
    /// Seated in a vehicle here.
    seated: bool,
    walk: Option<Walk>,
    told_ms: f64,
    /// Fighting: whether the stand-in can be hurt here now; its health as
    /// last read; the most health it takes (learnt when it would not take
    /// more); when its health was last set to the player's; since when it
    /// lies dead here though the player lives; whether the player was dead.
    hurtable: bool,
    health: Option<i32>,
    health_cap: Option<i32>,
    health_set_ms: f64,
    dead_here_ms: Option<f64>,
    was_dead: bool,
    /// How many times the log has said what befell this stand-in's health
    /// (it says so a limited number of times).
    noted: u8,
    /// One of the host's people, not a player (nothing is said of it in
    /// the log): their number among the host's people. What is done to
    /// their stand-in here is told to the host's game, which does it to
    /// the one themselves.
    of_the_crowd: bool,
    crowd_number: u16,
}

/// A vehicle here that one of the players drives: where a passenger's
/// stand-in can be seated.
#[derive(Clone, Copy)]
struct Seatable {
    id: Entity,
    model: u64,
    at: Vec3,
}

impl Avatar {
    fn new(view: &View) -> Avatar {
        Avatar {
            player: view.id,
            name: view.name.clone(),
            model: view.state.model,
            hold: ModelHold::default(),
            stage: Stage::None,
            car: Car::None,
            seated: false,
            walk: None,
            told_ms: f64::MIN,
            hurtable: false,
            health: None,
            health_cap: None,
            health_set_ms: f64::MIN,
            dead_here_ms: None,
            was_dead: false,
            noted: 0,
            of_the_crowd: false,
            crowd_number: 0,
        }
    }

    /// Tells the game of whoever this stand-in stands for that this game's
    /// player hurt them by `amount`.
    fn tell_hit(&self, amount: u16) {
        if self.of_the_crowd {
            victory_online::add_crowd_hit(self.crowd_number, self.model as u32, amount);
        } else {
            victory_online::add_hit(self.player, amount);
        }
    }

    /// Fighting between players, for this stand-in. What this game's
    /// player does to it (shoots it, hits it, runs it over) is told to its
    /// player's game as damage; what else befalls it here (this world's
    /// traffic, a fall) is not, and is mended. Its health is kept at its
    /// player's own: the player's game alone decides whether they die.
    /// Whether the stand-in is dead (and is not to be moved). `me` is this
    /// game's own player.
    unsafe fn fight(&mut self, id: Entity, me: Entity, state: &PlayerState, now: f64) -> bool {
        // SAFETY (whole body): as `update`.
        unsafe {
            let wanted = victory_online::fight_wanted();
            if wanted != self.hurtable {
                call(Native::SetEntityInvincible, Args::new().entity(id).flag(!wanted));
                self.hurtable = wanted;
                self.health = None;
                if wanted && !self.of_the_crowd {
                    let health = call(Native::GetEntityHealth, Args::new().entity(id)).map(|r| r[0] as i32);
                    tracing::info!(player = %self.name, ?health, theirs = state.health, "online: they can be hurt here now");
                }
            }
            if !wanted {
                return false;
            }
            let set_health = |health: i32| {
                call(
                    Native::SetEntityHealth,
                    Args::new()
                        .entity(id)
                        .int(health)
                        .entity([0, 0])
                        .flag(false)
                        .flag(false),
                );
            };
            let dead_here = asks(Native::IsEntityDead, id);
            if state.has(flag::DEAD) {
                // The player died: so does the stand-in, and it lies there
                // until they live again.
                if !dead_here {
                    set_health(0);
                }
                self.was_dead = true;
                self.health = None;
                self.dead_here_ms = None;
                return true;
            }
            if dead_here {
                // Killed here by this game's player: all the health it had
                // is the hit (their game says whether that kills them).
                if let Some(before) = self.health.take()
                    && before > 0
                {
                    let by_me = call(
                        Native::HasEntityBeenDamagedByEntity,
                        Args::new().entity(id).entity(me).flag(true).flag(true),
                    )
                    .is_some_and(|r| r[0] & 1 != 0);
                    if by_me {
                        let amount = before.min(i32::from(u16::MAX)) as u16;
                        self.tell_hit(amount);
                        if !self.of_the_crowd {
                            tracing::info!(player = %self.name, amount, "online: this player struck them down");
                        }
                    } else if !self.of_the_crowd {
                        tracing::info!(player = %self.name, before, "online: their stand-in died here, not by this player: not told");
                    }
                }
                // The player lives (again, or still: what killed the
                // stand-in here did not kill them): the stand-in is made
                // anew.
                let since = *self.dead_here_ms.get_or_insert(now);
                if self.was_dead || now - since > STAND_IN_BACK_MS {
                    self.remove();
                    self.was_dead = false;
                    self.dead_here_ms = None;
                    self.health = None;
                }
                return true;
            }
            self.was_dead = false;
            self.dead_here_ms = None;
            let Some(here) = call(Native::GetEntityHealth, Args::new().entity(id)).map(|r| r[0] as i32) else {
                return false;
            };
            // Less than at the last look: it was hurt here. By this game's
            // player (themselves, or what they drive), it counts.
            if let Some(before) = self.health
                && here < before
            {
                let by_me = call(
                    Native::HasEntityBeenDamagedByEntity,
                    Args::new().entity(id).entity(me).flag(true).flag(true),
                )
                .is_some_and(|r| r[0] & 1 != 0);
                if by_me {
                    let amount = (before - here).min(i32::from(u16::MAX)) as u16;
                    self.tell_hit(amount);
                    call(Native::ClearEntityLastDamageEntity, Args::new().entity(id));
                    if !self.of_the_crowd {
                        tracing::info!(player = %self.name, amount, "online: this player hurt them");
                    }
                } else if !self.of_the_crowd && self.noted < NOTED_AT_MOST {
                    // Said a limited number of times: what else befalls a
                    // stand-in here is not told to its player, and this
                    // line is how a session's log shows it happened.
                    self.noted += 1;
                    tracing::info!(player = %self.name, before, here, "online: their stand-in lost health here, not by this player: not told");
                }
            }
            self.health = Some(here);
            // Kept at the player's own health (as far as a stand-in takes).
            let theirs = i32::from(state.health).min(self.health_cap.unwrap_or(i32::MAX));
            if theirs > 0 && theirs != here && now - self.health_set_ms >= HEALTH_SET_EVERY_MS {
                self.health_set_ms = now;
                set_health(theirs);
                let after = call(Native::GetEntityHealth, Args::new().entity(id)).map_or(theirs, |r| r[0] as i32);
                if after < theirs {
                    if self.health_cap != Some(after) && !self.of_the_crowd {
                        tracing::info!(player = %self.name, theirs, takes = after, "online: their stand-in takes less health than they have");
                    }
                    self.health_cap = Some(after);
                }
                self.health = Some(after);
            }
            false
        }
    }

    /// Takes everything of this stand-in out of the world.
    unsafe fn remove(&mut self) {
        // SAFETY (whole body): on the script thread; an entity is touched
        // only while the title says it is there.
        unsafe {
            if let Stage::Here { ped, id } = self.stage
                && exists(id)
            {
                engine::destroy(ped);
            }
            self.remove_car();
            self.hold.release();
        }
        self.stage = Stage::None;
        self.seated = false;
        self.walk = None;
    }

    unsafe fn remove_car(&mut self) {
        // SAFETY: as `remove`.
        unsafe { drop_car(&mut self.car) };
    }

    /// The vehicle this stand-in drives here, if it is here.
    fn seatable(&self, state: &PlayerState) -> Option<Seatable> {
        match self.car {
            Car::Here { model, id, .. } if state.has(flag::IN_VEHICLE) && state.vehicle.seat == -1 => {
                Some(Seatable {
                    id,
                    model,
                    at: state.vehicle.position,
                })
            }
            _ => None,
        }
    }

    /// One step: makes what is not made yet, moves what is.
    unsafe fn update(&mut self, view: &View, me: Entity, now: f64, seats: &[Seatable], tune: &Tune) {
        let state = &view.state;
        // SAFETY (whole body): on the script thread; entities are touched
        // only while the title says they are there.
        unsafe {
            // Another character: start over as them.
            if state.model != 0 && state.model != self.model {
                self.remove();
                self.model = state.model;
            }
            match self.stage {
                Stage::None => {
                    if self.model == 0 || !engine::can_people() {
                        return;
                    }
                    let Some(number) = engine::model_number(self.model) else {
                        if !self.of_the_crowd {
                            tracing::warn!(player = %self.name, model = format_args!("{:#x}", self.model), "online: this game has no such character model");
                        }
                        self.stage = Stage::Failed { until: now + 6.0 * RETRY_MS };
                        return;
                    };
                    self.hold = ModelHold::ask(number);
                    self.stage = Stage::Loading { number, since: now };
                }
                Stage::Loading { number, since } => {
                    if self.hold.loaded() {
                        match engine::make_person(number, state.position, state.heading, state.outfit)
                            .and_then(|ped| Some((ped, script_id(ped)?)))
                        {
                            Some((ped, id)) => {
                                keep(id);
                                call(
                                    Native::SetBlockingOfNonTemporaryEvents,
                                    Args::new().entity(id).flag(true),
                                );
                                call(Native::SetPedKeepTask, Args::new().entity(id).flag(true));
                                call(Native::SetPedCanRagdoll, Args::new().entity(id).flag(false));
                                if !self.of_the_crowd {
                                    tracing::info!(player = %self.name, "online: is here");
                                }
                                self.stage = Stage::Here { ped, id };
                                self.walk = None;
                                self.seated = false;
                                // Made so that nothing hurts it: fighting,
                                // if it is on, changes that at the next step.
                                self.hurtable = false;
                                self.health = None;
                            }
                            None => {
                                if !self.of_the_crowd {
                                    tracing::warn!(player = %self.name, "online: the game did not make their character");
                                }
                                self.hold.release();
                                self.stage = Stage::Failed { until: now + RETRY_MS };
                            }
                        }
                    } else if now - since > MODEL_WAIT_MS {
                        self.hold.release();
                        self.stage = Stage::Failed { until: now + RETRY_MS };
                    }
                }
                Stage::Failed { until } => {
                    if now >= until {
                        self.stage = Stage::None;
                    }
                }
                Stage::Here { id, .. } => {
                    if !exists(id) {
                        // The title took them away (a new game, a mission's
                        // clean-up): made again at the next step.
                        self.hold.release();
                        self.stage = Stage::None;
                        self.seated = false;
                        return;
                    }
                    if self.fight(id, me, state, now) {
                        return;
                    }
                    if state.has(flag::IN_VEHICLE) {
                        self.ride(id, state, now, seats, tune);
                    } else {
                        self.on_foot(id, state, now, tune);
                    }
                }
            }
        }
    }

    unsafe fn on_foot(&mut self, id: Entity, state: &PlayerState, now: f64, tune: &Tune) {
        // SAFETY (whole body): as `update`.
        unsafe {
            if self.seated {
                call(
                    Native::ClearPedTasksImmediately,
                    Args::new().entity(id).flag(false).flag(false),
                );
                place(id, state.position, state.heading);
                self.seated = false;
                self.walk = None;
            }
            let (Some(here), Some(facing)) = (coords(id), heading(id)) else {
                return;
            };
            if far(here, state.position) > tune.warp_m {
                place(id, state.position, state.heading);
                self.walk = None;
                return;
            }
            let Some(next) = walk_for(state, here, facing, tune) else {
                return;
            };
            let soon = now - self.told_ms < f64::from(tune.every_ms);
            if (soon && !changes_kind(self.walk.as_ref(), &next))
                || !worth_telling(self.walk.as_ref(), &next, tune)
            {
                return;
            }
            let mut args = Args::new().entity(id);
            for cell in walk_cells(&next) {
                args = args.cell(cell);
            }
            call(Native::TaskGoStraightToCoord, args);
            self.walk = Some(next);
            self.told_ms = now;
        }
    }

    unsafe fn ride(
        &mut self,
        id: Entity,
        state: &PlayerState,
        now: f64,
        seats: &[Seatable],
        tune: &Tune,
    ) {
        let want = &state.vehicle;
        // SAFETY (whole body): as `update`.
        unsafe {
            if want.seat != -1 {
                // A passenger: in the driver's vehicle, if that is here.
                let host = seats
                    .iter()
                    .find(|s| s.model == want.model && far(s.at, want.position) < 4.0);
                match host {
                    Some(host) if !self.seated => {
                        call(
                            Native::SetPedIntoVehicle,
                            Args::new().entity(id).entity(host.id).int(i32::from(want.seat)),
                        );
                        self.seated = true;
                        self.walk = None;
                    }
                    Some(_) => {}
                    None => {
                        if self.seated {
                            call(
                                Native::ClearPedTasksImmediately,
                                Args::new().entity(id).flag(false).flag(false),
                            );
                            self.seated = false;
                        }
                        // Not here: they stand where the vehicle is.
                        if coords(id).is_none_or(|here| far(here, want.position) > 2.0) {
                            place(id, want.position, state.heading);
                        }
                    }
                }
                return;
            }
            if !engine::can_vehicles() || want.model == 0 {
                return;
            }
            // Another vehicle than the one made for them: that one goes.
            let other = match self.car {
                Car::None => false,
                Car::Loading { model, .. }
                | Car::Asked { model, .. }
                | Car::Here { model, .. }
                | Car::Failed { model, .. } => model != want.model,
            };
            if other {
                if self.seated {
                    call(
                        Native::ClearPedTasksImmediately,
                        Args::new().entity(id).flag(false).flag(false),
                    );
                    self.seated = false;
                }
                self.remove_car();
            }
            let Some(vid) = car_step(&mut self.car, want, now) else {
                match self.car {
                    // The title took it away: made again at the next step.
                    Car::None => self.seated = false,
                    // Meanwhile they stand where the vehicle is.
                    Car::Failed { .. } => {
                        if coords(id).is_none_or(|here| far(here, want.position) > 3.0) {
                            place(id, want.position, state.heading);
                        }
                    }
                    _ => {}
                }
                return;
            };
            if !self.seated {
                call(
                    Native::SetPedIntoVehicle,
                    Args::new().entity(id).entity(vid).int(-1),
                );
                self.seated = true;
                self.walk = None;
            }
            let Some(here) = coords(vid) else { return };
            if far(here, want.position) > tune.car_warp_m {
                place(vid, want.position, want.rotation[2]);
            }
            call(
                Native::SetEntityRotation,
                Args::new().entity(vid).vector(want.rotation).int(2).flag(true),
            );
            call(
                Native::SetEntityVelocity,
                Args::new().entity(vid).vector(steer(want, here, tune)),
            );
        }
    }
}

/// Takes a vehicle made here out of the world, or lets go of what was
/// asked for it.
unsafe fn drop_car(car: &mut Car) {
    // SAFETY: on the script thread; an entity is touched only while the
    // title says it is there.
    unsafe {
        match *car {
            Car::Here { model, entity, id } => {
                if exists(id) {
                    engine::destroy(entity);
                }
                call(Native::SetModelAsNoLongerNeeded, Args::new().cell(model));
            }
            Car::Loading { model, .. } | Car::Asked { model, .. } => {
                call(Native::SetModelAsNoLongerNeeded, Args::new().cell(model));
            }
            Car::None | Car::Failed { .. } => {}
        }
    }
    *car = Car::None;
}

/// One step of having a vehicle of `want`'s model here, where `want` says:
/// its model is loaded, the title is asked for it, and it is looked for
/// among the world's vehicles. The vehicle, once it is here.
unsafe fn car_step(car: &mut Car, want: &VehicleState, now: f64) -> Option<Entity> {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        match car {
            Car::None => {
                if !asks_model(Native::IsModelValid, want.model) {
                    *car = Car::Failed {
                        model: want.model,
                        until: now + 6.0 * RETRY_MS,
                    };
                    return None;
                }
                call(Native::RequestModel, Args::new().cell(want.model).flag(false));
                *car = Car::Loading {
                    model: want.model,
                    since: now,
                };
                None
            }
            Car::Loading { model, since } => {
                let (model, since) = (*model, *since);
                if asks_model(Native::HasModelLoaded, model) {
                    let mut before = Vec::with_capacity(256);
                    engine::each_vehicle(|v| before.push(v));
                    let at = [want.position[0], want.position[1], want.position[2] + 0.3];
                    *car = if engine::ask_vehicle(model, at, want.rotation[2]) {
                        Car::Asked {
                            model,
                            since: now,
                            at,
                            before,
                        }
                    } else {
                        Car::Failed {
                            model,
                            until: now + RETRY_MS,
                        }
                    };
                } else if now - since > MODEL_WAIT_MS {
                    call(Native::SetModelAsNoLongerNeeded, Args::new().cell(model));
                    *car = Car::Failed {
                        model,
                        until: now + RETRY_MS,
                    };
                }
                None
            }
            Car::Asked {
                model,
                since,
                at,
                before,
            } => {
                let (model, since, at) = (*model, *since, *at);
                let mut found = None;
                engine::each_vehicle(|v| {
                    if found.is_none()
                        && !before.contains(&v)
                        && engine::model_key(v) == Some(model)
                        && let Some(vid) = script_id(v)
                        && coords(vid).is_some_and(|c| far(c, at) < 12.0)
                    {
                        found = Some((v, vid));
                    }
                });
                if let Some((entity, vid)) = found {
                    keep(vid);
                    call(
                        Native::SetVehicleEngineOn,
                        Args::new().entity(vid).flag(true).flag(true).flag(false),
                    );
                    *car = Car::Here {
                        model,
                        entity,
                        id: vid,
                    };
                } else if now - since > CAR_WAIT_MS {
                    call(Native::SetModelAsNoLongerNeeded, Args::new().cell(model));
                    *car = Car::Failed {
                        model,
                        until: now + RETRY_MS,
                    };
                }
                None
            }
            Car::Here { id: vid, .. } => {
                let vid = *vid;
                if !exists(vid) {
                    *car = Car::None;
                    return None;
                }
                Some(vid)
            }
            Car::Failed { until, .. } => {
                if now >= *until {
                    *car = Car::None;
                }
                None
            }
        }
    }
}

unsafe fn asks_model(native: Native, model: u64) -> bool {
    // SAFETY: as this function's caller's.
    unsafe { call(native, Args::new().cell(model)) }.is_some_and(|r| r[0] as u8 != 0)
}

struct World {
    avatars: Vec<Avatar>,
    sampled_ms: f64,
    /// Joined: where the putting of the player beside the host stands.
    beside: Beside,
    /// The others' blips on the map.
    map: OnMap,
    /// The people of the world: hosting, where each was at the last reading
    /// (their number, themselves, what they rode in); joined, the host's
    /// people as shown here (their number, their stand-in).
    crowd_was: Vec<(u16, Option<(f64, Vec3)>, Option<(f64, Vec3)>)>,
    crowd: Vec<(u16, Avatar)>,
    /// Joined: the host's empty vehicles as shown here (their number, the
    /// vehicle made for them).
    parked: Vec<(u16, Car)>,
    crowd_ms: f64,
    /// When the world's clock and weather were last told or followed.
    world_ms: f64,
    /// Joined: the weather is held at the host's (to be let go at the end).
    weather_held: bool,
    /// Where the player (and their vehicle) was at the last reading, for
    /// their speed: the title has no command that tells it.
    was: Option<(f64, Vec3)>,
    car_was: Option<(f64, Vec3)>,
    tune: Tune,
    /// When the tuning file was last looked at, and the file's own time
    /// then.
    tune_looked_ms: f64,
    tune_stamp: Option<std::time::SystemTime>,
}

static WORLD: Mutex<World> = Mutex::new(World {
    avatars: Vec::new(),
    sampled_ms: f64::MIN,
    beside: Beside::NotYet { since_ms: f64::MIN },
    map: OnMap {
        keeper: None,
        keeper_ms: f64::MIN,
        ridden: Vec::new(),
        choosing_ms: f64::MIN,
        style: None,
        tried_ms: f64::MIN,
        blips: Vec::new(),
        moved_ms: f64::MIN,
    },
    crowd_was: Vec::new(),
    crowd: Vec::new(),
    parked: Vec::new(),
    crowd_ms: f64::MIN,
    world_ms: f64::MIN,
    weather_held: false,
    was: None,
    car_was: None,
    tune: Tune::DEFAULT,
    tune_looked_ms: f64::MIN,
    tune_stamp: None,
});

/// Where the tuning file is, if whoever embeds this named one.
static TUNE_FILE: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// Names the file whose `name=value` lines change how the stand-ins are
/// moved while the game runs (see [`Tune`]).
pub fn set_tune_file(file: std::path::PathBuf) {
    *TUNE_FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
}

/// Reads the tuning file again if it changed (looked at once a second).
fn retune(world: &mut World, now: f64) {
    if now - world.tune_looked_ms < 1000.0 {
        return;
    }
    world.tune_looked_ms = now;
    let Some(file) = TUNE_FILE.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    let stamp = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    if stamp == world.tune_stamp {
        return;
    }
    world.tune_stamp = stamp;
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let tune = Tune::DEFAULT.with(&text);
    if tune != world.tune {
        tracing::info!(?tune, "online: how the stand-ins are moved (online-tune.txt)");
        world.tune = tune;
        // Told again with the new values.
        for avatar in &mut world.avatars {
            avatar.walk = None;
            avatar.told_ms = f64::MIN;
        }
    }
}

/// An entity's speed as the title itself has it (in the world's axes),
/// if it tells.
unsafe fn velocity_of(entity: Entity) -> Option<Vec3> {
    // SAFETY: as this function's caller's.
    let r = unsafe { call(Native::GetEntitySpeedVector, Args::new().entity(entity).flag(false)) }?;
    Some(vector_of(r)).filter(|v| v.iter().all(|c| c.is_finite() && c.abs() < 500.0))
}

/// The speed between two readings of a place; none across a jump.
fn speed(was: &mut Option<(f64, Vec3)>, now: f64, at: Vec3) -> Vec3 {
    let out = match *was {
        Some((then, there)) if now > then && now - then < 500.0 && far(at, there) < 60.0 => {
            let dt = ((now - then) / 1000.0) as f32;
            [
                (at[0] - there[0]) / dt,
                (at[1] - there[1]) / dt,
                (at[2] - there[2]) / dt,
            ]
        }
        _ => [0.0; 3],
    };
    *was = Some((now, at));
    out
}

/// A person's state, read from the title: the player's own, or one of the
/// world's people. `was` and `car_was` are where they (and what they ride
/// in) were at the last reading, for their speed.
unsafe fn sample(
    was: &mut Option<(f64, Vec3)>,
    car_was: &mut Option<(f64, Vec3)>,
    me: Entity,
    now: f64,
) -> Option<PlayerState> {
    // SAFETY (whole body): on the script thread, with a person's id.
    unsafe {
        let position = coords(me)?;
        // The speed the title has for them; failing that, the way gone
        // since the last reading.
        let gone = speed(was, now, position);
        let mut state = PlayerState {
            // When this was read: those who are shown it place it in time
            // by this, not by when it happened to be sent.
            time: (now as u32).max(1),
            position,
            velocity: velocity_of(me).unwrap_or(gone),
            heading: heading(me)?,
            health: call(Native::GetEntityHealth, Args::new().entity(me))
                .map_or(0, |r| (r[0] as i32).clamp(0, i32::from(u16::MAX)) as u16),
            model: model(me),
            outfit: engine::ped_of(me).map_or(0, |ped| engine::outfit_of(ped)),
            gait: if asks(Native::IsPedSprinting, me) {
                Gait::Sprint
            } else if asks(Native::IsPedRunning, me) {
                Gait::Run
            } else if asks(Native::IsPedWalking, me) {
                Gait::Walk
            } else {
                Gait::Still
            },
            ..PlayerState::default()
        };
        for (native, bit) in [
            (Native::IsPedJumping, flag::JUMPING),
            (Native::IsPedFalling, flag::IN_AIR),
            (Native::IsPedSwimming, flag::SWIMMING),
            (Native::IsPedRagdoll, flag::RAGDOLL),
            (Native::IsEntityDead, flag::DEAD),
        ] {
            if asks(native, me) {
                state.flags |= bit;
            }
        }
        // Seated, not on the way in or out: only then do the others put the
        // stand-in into a vehicle.
        let seated = call(
            Native::IsPedInAnyVehicle,
            Args::new().entity(me).flag(false).flag(false).flag(false),
        )
        .is_some_and(|r| r[0] as u8 != 0);
        match vehicle_of(me).filter(|_| seated) {
            Some(vehicle) => {
                let at = coords(vehicle)?;
                let rotation = call(
                    Native::GetEntityRotation,
                    Args::new().entity(vehicle).int(2),
                )
                .map(vector_of)
                .filter(|r| r.iter().all(|c| c.is_finite()))?;
                // The driver's seat is the one every vehicle has; anyone
                // else rides (seat 0 here: which seat is not told apart).
                let drives = call(
                    Native::GetPedInVehicleSeat,
                    Args::new().entity(vehicle).int(-1),
                )
                .and_then(entity_of)
                    == Some(me);
                state.flags |= flag::IN_VEHICLE;
                state.vehicle = VehicleState {
                    model: model(vehicle),
                    position: at,
                    rotation,
                    velocity: {
                        let gone = speed(car_was, now, at);
                        velocity_of(vehicle).unwrap_or(gone)
                    },
                    seat: if drives { -1 } else { 0 },
                };
            }
            None => *car_was = None,
        }
        Some(state)
    }
}

/// A stand-in that lies dead here while its player lives is made anew
/// after this long.
const STAND_IN_BACK_MS: f64 = 2_500.0;
/// A stand-in's health is set to its player's at most this often.
const HEALTH_SET_EVERY_MS: f64 = 400.0;
/// How many times the log says of one stand-in that it lost health here
/// by something other than this game's player.
const NOTED_AT_MOST: u8 = 40;

/// The name-hash the title knows its named things by (blip styles among
/// them): of the name in small letters.
const fn name_hash(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut hash = 0u32;
    let mut i = 0;
    while i < bytes.len() {
        hash = hash.wrapping_add(bytes[i].to_ascii_lowercase() as u32);
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
        i += 1;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

/// The blip styles tried for the other players, the liked ones first. Which
/// of them this build has is found by trying (a style it has not makes no
/// blip); the last is one the title's own code makes blips of, so it is
/// there.
const BLIP_STYLES: [(&str, u32); 14] = {
    const NAMES: [&str; 14] = [
        "BLIP_STYLE_FRIENDLY",
        "BLIP_STYLE_FRIEND",
        "BLIP_STYLE_OTHER_PLAYER",
        "BLIP_STYLE_MP_PLAYER",
        "BLIP_STYLE_PLAYER",
        "BLIP_STYLE_COMPANION",
        "BLIP_STYLE_ALLY",
        "BLIP_STYLE_NEUTRAL",
        "BLIP_STYLE_OBJECTIVE",
        "BLIP_STYLE_ENEMY",
        "BLIP_STYLE_DEBUG_GREEN",
        "BLIP_STYLE_DEBUG_BLUE",
        "BLIP_STYLE_DEBUG_YELLOW",
        "BLIP_STYLE_DEBUG_PINK",
    ];
    let mut out = [("", 0u32); 14];
    let mut i = 0;
    while i < NAMES.len() {
        out[i] = (NAMES[i], name_hash(NAMES[i]));
        i += 1;
    }
    out
};
// The two styles the title's own code names, as it names them.
const _: () = assert!(name_hash("BLIP_STYLE_DEBUG_PINK") == 0x9a7f_b0bf && name_hash("BLIP_STYLE_NORTH") == 0xa41c_8e01);

/// The other players on the map: a blip each, kept where they are. A blip
/// made by a script command is the keeping of the script that ran when it
/// was made (known to that script only, gone when it ends), so one script
/// is chosen, the one the layer rides on most, and blips are made, moved
/// and taken away only while riding on it.
struct OnMap {
    /// The script that keeps the blips, and when the layer last rode on it.
    keeper: Option<u32>,
    keeper_ms: f64,
    /// While choosing: how often each script was ridden on, and since when.
    ridden: Vec<(u32, u32)>,
    choosing_ms: f64,
    /// The style that made a blip; when the styles were last all tried in vain.
    style: Option<u32>,
    tried_ms: f64,
    /// (player, blip).
    blips: Vec<(u8, i32)>,
    moved_ms: f64,
}

/// The keeper is chosen from this long of riding; one not ridden on for
/// this long has ended (and its blips with it), and another is chosen.
const KEEPER_CHOICE_MS: f64 = 3_000.0;
const KEEPER_GONE_MS: f64 = 20_000.0;
/// Blips are moved this often; styles found wanting are tried again after
/// this long.
const BLIPS_EVERY_MS: f64 = 250.0;
const STYLES_AGAIN_MS: f64 = 60_000.0;

/// Takes a blip away (on its keeper's script).
unsafe fn remove_blip(blip: i32) {
    let mut handle = blip as u32 as u64;
    // SAFETY: a command of the title, on its script thread; it reads the
    // blip's number from where it is told and writes 0 there.
    unsafe { call(Native::RemoveBlip, Args::new().cell(&raw mut handle as u64)) };
}

/// Makes a blip at `at` (on its keeper's script), of the style found to
/// work, finding one first.
unsafe fn add_blip(map: &mut OnMap, at: Vec3, now: f64) -> Option<i32> {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        let make = |style: u32| -> Option<i32> {
            let blip = call(Native::BlipAddForCoords, Args::new().cell(u64::from(style)).vector(at))?[0] as i32;
            if blip == 0 {
                return None;
            }
            if call(Native::DoesBlipExist, Args::new().int(blip)).is_some_and(|r| r[0] & 1 != 0) {
                Some(blip)
            } else {
                // A number with no blip behind it: given back.
                remove_blip(blip);
                None
            }
        };
        if let Some(style) = map.style {
            return make(style);
        }
        if now - map.tried_ms < STYLES_AGAIN_MS {
            return None;
        }
        for (name, style) in BLIP_STYLES {
            if let Some(blip) = make(style) {
                tracing::info!(style = name, "online: the other players are on the map");
                map.style = Some(style);
                return Some(blip);
            }
        }
        map.tried_ms = now;
        tracing::warn!("online: no blip style this build has was found: the others are not on the map");
        None
    }
}

/// Keeps a blip on the map where each of the others is; with `views` empty
/// (or the setting off) takes them away.
///
/// # Safety
/// On the title's script thread.
unsafe fn show_on_map(map: &mut OnMap, views: &[View], now: f64) {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        let wanted = victory_online::map_wanted();
        if !wanted && map.blips.is_empty() {
            return;
        }
        let Some(script) = engine::script_now() else {
            return;
        };
        match map.keeper {
            None => {
                if map.choosing_ms == f64::MIN {
                    map.choosing_ms = now;
                    map.ridden.clear();
                }
                match map.ridden.iter_mut().find(|(s, _)| *s == script) {
                    Some((_, times)) => *times += 1,
                    None => map.ridden.push((script, 1)),
                }
                if now - map.choosing_ms < KEEPER_CHOICE_MS {
                    return;
                }
                let keeper = map.ridden.iter().max_by_key(|(_, times)| *times).map(|(s, _)| *s);
                map.keeper = keeper;
                map.keeper_ms = now;
                map.choosing_ms = f64::MIN;
                // What an earlier keeper kept went with it.
                map.blips.clear();
                if keeper != Some(script) {
                    return;
                }
            }
            Some(keeper) if keeper != script => {
                if now - map.keeper_ms > KEEPER_GONE_MS {
                    map.keeper = None;
                }
                return;
            }
            Some(_) => map.keeper_ms = now,
        }
        // On the keeper's script from here on.
        let shown = |player: u8| wanted && views.iter().any(|v| v.id == player);
        for (player, blip) in &map.blips {
            if !shown(*player) {
                remove_blip(*blip);
            }
        }
        map.blips.retain(|(player, _)| shown(*player));
        if !wanted || now - map.moved_ms < BLIPS_EVERY_MS {
            return;
        }
        map.moved_ms = now;
        for view in views {
            let at = if view.state.has(flag::IN_VEHICLE) {
                view.state.vehicle.position
            } else {
                view.state.position
            };
            let known = map.blips.iter().position(|(player, _)| *player == view.id);
            let there = known.is_some_and(|i| {
                call(Native::DoesBlipExist, Args::new().int(map.blips[i].1)).is_some_and(|r| r[0] & 1 != 0)
            });
            match (known, there) {
                (Some(i), true) => {
                    call(Native::SetBlipCoords, Args::new().int(map.blips[i].1).vector(at));
                }
                (Some(i), false) => match add_blip(map, at, now) {
                    Some(blip) => map.blips[i].1 = blip,
                    None => {
                        map.blips.remove(i);
                    }
                },
                (None, _) => {
                    if let Some(blip) = add_blip(map, at, now) {
                        map.blips.push((view.id, blip));
                    }
                }
            }
        }
    }
}

/// The host's people: those within this far of the host are told, no more
/// than this many (the nearest), this often.
const CROWD_REACH_M: f32 = 70.0;
const CROWD_MOST: usize = 20;
const CROWD_EVERY_MS: f64 = 200.0;
/// A joined game shows those of them within this far of its own player.
const CROWD_SHOWN_M: f32 = 150.0;
/// The host's empty vehicles are told among its people, under numbers with
/// this bit set (a state with no person in it); no more than this many.
const EMPTY_CAR: u16 = 0x8000;
const EMPTY_CARS_MOST: usize = 12;

/// Hosting: tells the session the people near the player (not the player,
/// not the others' stand-ins): the nearest, each under their place in the
/// title's pool of people.
///
/// # Safety
/// On the title's script thread; `me` is the player's own character.
unsafe fn tell_crowd(world: &mut World, me: Entity, here: Vec3, now: f64) {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        let mine = engine::ped_of(me);
        let stand_ins: Vec<usize> = world
            .avatars
            .iter()
            .filter_map(|a| match a.stage {
                Stage::Here { ped, .. } => Some(ped),
                _ => None,
            })
            .collect();
        // Who is near: (how far, their number, their id).
        let mut near: Vec<(f32, u16, Entity)> = Vec::new();
        engine::each_person(|number, record| {
            if Some(record) == mine || stand_ins.contains(&record) {
                return;
            }
            let Some(id) = script_id(record) else { return };
            let Some(at) = coords(id) else { return };
            let apart = far(at, here);
            if apart <= CROWD_REACH_M {
                near.push((apart, number, id));
            }
        });
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(CROWD_MOST);
        world.crowd_was.retain(|(number, _, _)| near.iter().any(|(_, n, _)| n == number));
        let mut people = Vec::with_capacity(near.len());
        for (_, number, id) in near {
            let slot = match world.crowd_was.iter().position(|(n, _, _)| *n == number) {
                Some(slot) => slot,
                None => {
                    world.crowd_was.push((number, None, None));
                    world.crowd_was.len() - 1
                }
            };
            let (_, was, car_was) = &mut world.crowd_was[slot];
            if let Some(state) = sample(was, car_was, id, now) {
                people.push((number, state));
            }
        }
        // The empty vehicles near the player (nobody at the wheel; not the
        // vehicles made here for the others' stand-ins): told as a state
        // with no person in it, under numbers of their own.
        let made_here: Vec<usize> = world
            .avatars
            .iter()
            .filter_map(|a| match a.car {
                Car::Here { entity, .. } => Some(entity),
                _ => None,
            })
            .collect();
        let mut empty: Vec<(f32, u16, Entity, Vec3)> = Vec::new();
        engine::each_vehicle_at(|number, record| {
            if number >= EMPTY_CAR || made_here.contains(&record) {
                return;
            }
            let Some(id) = script_id(record) else { return };
            let Some(at) = coords(id) else { return };
            let apart = far(at, here);
            if apart > CROWD_REACH_M {
                return;
            }
            let driven = call(Native::GetPedInVehicleSeat, Args::new().entity(id).int(-1))
                .and_then(entity_of)
                .is_some();
            if !driven {
                empty.push((apart, number, id, at));
            }
        });
        empty.sort_by(|a, b| a.0.total_cmp(&b.0));
        empty.truncate(EMPTY_CARS_MOST);
        for (_, number, id, at) in empty {
            let Some(rotation) = call(Native::GetEntityRotation, Args::new().entity(id).int(2))
                .map(vector_of)
                .filter(|r| r.iter().all(|c| c.is_finite()))
            else {
                continue;
            };
            let model = model(id);
            if model == 0 {
                continue;
            }
            people.push((
                EMPTY_CAR | number,
                PlayerState {
                    time: (now as u32).max(1),
                    flags: flag::IN_VEHICLE,
                    position: at,
                    vehicle: VehicleState {
                        model,
                        position: at,
                        rotation,
                        velocity: [0.0; 3],
                        seat: 0,
                    },
                    ..PlayerState::default()
                },
            ));
        }
        victory_online::tell_crowd(people);
        // What joined players' games saw done to their stand-ins for these
        // people is done to the people themselves: by the stand-in of the
        // player who did it, so that the one hurt knows whom to answer.
        for (from, number, check, amount) in victory_online::take_crowd_hits() {
            let Some(record) = engine::person_at(number) else { continue };
            if Some(record) == mine || engine::model_key(record).map(|k| k as u32) != Some(check) {
                continue;
            }
            let Some(id) = script_id(record) else { continue };
            let Some(health) = call(Native::GetEntityHealth, Args::new().entity(id)).map(|r| r[0] as i32) else {
                continue;
            };
            if health <= 0 {
                continue;
            }
            let by = world
                .avatars
                .iter()
                .find(|a| a.player == from)
                .and_then(|a| match a.stage {
                    Stage::Here { id, .. } => Some(id),
                    _ => None,
                })
                .unwrap_or([0, 0]);
            call(
                Native::SetEntityHealth,
                Args::new()
                    .entity(id)
                    .int((health - i32::from(amount)).max(0))
                    .entity(by)
                    .flag(false)
                    .flag(false),
            );
        }
    }
}

/// Joined: this game's own people and traffic are turned off (for the
/// frame: asked again at every step), and the host's are shown, each as a
/// player's stand-in is.
///
/// # Safety
/// On the title's script thread; `me` is the player's own character.
unsafe fn follow_crowd(world: &mut World, me: Entity, now: f64, seats: &[Seatable], tune: &Tune) {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        for native in [
            Native::SetPedDensityMultiplierThisFrame,
            Native::SetScenarioPedDensityMultiplierThisFrame,
            Native::SetAmbientPedDensityMultiplierThisFrame,
            Native::SetVehicleDensityMultiplierThisFrame,
            Native::SetRandomVehicleDensityMultiplierThisFrame,
            Native::SetParkedVehicleDensityMultiplierThisFrame,
        ] {
            call(native, Args::new().float(0.0));
        }
        // Only those near this game's player are shown: far off, the
        // world they would stand in is not loaded here.
        let Some(here) = coords(me) else { return };
        let mut views = victory_online::crowd_views();
        views.retain(|(_, state)| far(state.position, here) <= CROWD_SHOWN_M);
        // Who is gone from the host's world (or far from here) goes from here.
        for (number, avatar) in &mut world.crowd {
            if !views.iter().any(|(n, _)| n == number) {
                avatar.remove();
            }
        }
        world.crowd.retain(|(number, _)| views.iter().any(|(n, _)| n == number));
        // The vehicle this game's player sits in is theirs to drive, also
        // if it is one of the host's empty ones made here.
        let mine = vehicle_of(me);
        for (number, car) in &mut world.parked {
            if !views.iter().any(|(n, _)| n == number) {
                match car {
                    // Gone from the host's world: from here too, unless
                    // this game's player has taken it (then it is let be).
                    Car::Here { id, .. } if Some(*id) == mine => *car = Car::None,
                    _ => drop_car(car),
                }
            }
        }
        world.parked.retain(|(number, _)| views.iter().any(|(n, _)| n == number));
        for (number, state) in views {
            if number & EMPTY_CAR != 0 {
                // An empty vehicle: made here, and kept where the host's
                // stands.
                if !engine::can_vehicles() || state.vehicle.model == 0 {
                    continue;
                }
                let at = match world.parked.iter().position(|(n, _)| *n == number) {
                    Some(at) => at,
                    None => {
                        if world.parked.len() >= EMPTY_CARS_MOST {
                            continue;
                        }
                        world.parked.push((number, Car::None));
                        world.parked.len() - 1
                    }
                };
                let car = &mut world.parked[at].1;
                // Another vehicle under that number: the old one goes.
                let other = match car {
                    Car::None => false,
                    Car::Loading { model, .. }
                    | Car::Asked { model, .. }
                    | Car::Here { model, .. }
                    | Car::Failed { model, .. } => *model != state.vehicle.model,
                };
                if other {
                    drop_car(car);
                }
                if let Some(vid) = car_step(car, &state.vehicle, now)
                    && Some(vid) != mine
                    && coords(vid).is_some_and(|c| far(c, state.vehicle.position) > 1.0)
                {
                    place(vid, state.vehicle.position, state.vehicle.rotation[2]);
                    call(
                        Native::SetEntityRotation,
                        Args::new().entity(vid).vector(state.vehicle.rotation).int(2).flag(true),
                    );
                }
                continue;
            }
            let view = View {
                id: 0,
                name: String::new(),
                state,
            };
            let at = match world.crowd.iter().position(|(n, _)| *n == number) {
                Some(at) => at,
                None => {
                    if world.crowd.len() >= CROWD_MOST {
                        continue;
                    }
                    let mut avatar = Avatar::new(&view);
                    avatar.of_the_crowd = true;
                    avatar.crowd_number = number;
                    world.crowd.push((number, avatar));
                    world.crowd.len() - 1
                }
            };
            world.crowd[at].1.update(&view, me, now, seats, tune);
        }
    }
}

/// Takes the host's people out of this game (the setting went off, or the
/// session ended).
unsafe fn dismiss_crowd(world: &mut World) {
    for (_, avatar) in &mut world.crowd {
        // SAFETY: on the title's script thread.
        unsafe { avatar.remove() };
    }
    world.crowd.clear();
    world.crowd_was.clear();
    for (_, car) in &mut world.parked {
        // SAFETY: on the title's script thread.
        unsafe { drop_car(car) };
    }
    world.parked.clear();
}

/// A joined player is put beside the host once, at the start of the
/// session: where that stands.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Beside {
    /// The host is not known yet (or the player is not in the world).
    NotYet { since_ms: f64 },
    /// The player was moved to `to` and is held still there until the
    /// ground under them is loaded.
    Held { to: Vec3, since_ms: f64 },
    /// Done for this session (moved, near already, or given up).
    Done,
}

/// How far from the host a joined player is put, and how near they must be
/// already for nothing to be done.
const BESIDE_M: f32 = 5.0;
const NEAR_ALREADY_M: f32 = 30.0;
/// The player is held still at least this long after the move, and at most
/// this long if the ground does not say it is loaded.
const HELD_AT_LEAST_MS: f64 = 1_500.0;
const HELD_AT_MOST_MS: f64 = 12_000.0;
/// Waiting for the host to be known, or for the player to be on foot, is
/// given up after this long: the player stays where they are.
const BESIDE_GIVEN_UP_MS: f64 = 90_000.0;

/// The ground's height under `at` (looked for from a little above), if the
/// ground there is loaded.
///
/// # Safety
/// On the title's script thread.
unsafe fn ground_under(at: Vec3) -> Option<f32> {
    let (mut height, mut normal) = (0f32, [0f32; 4]);
    // SAFETY: a command of the title, on its script thread; it writes the
    // height and the ground's normal into the two places it is given.
    let found = unsafe {
        call(
            Native::GetGroundZAndNormalFor3dCoord,
            Args::new()
                .vector([at[0], at[1], at[2] + 2.0])
                .cell(&raw mut height as u64)
                .cell(&raw mut normal as u64),
        )
    }?;
    (found[0] & 1 != 0 && height.is_finite()).then_some(height)
}

/// Joined: puts the player beside the host, once, at the start of the
/// session. The host is the first of the others (the one who was in the
/// session first). On foot only; held still until the ground is there, so
/// that a player moved far does not fall through a world not yet loaded.
///
/// # Safety
/// On the title's script thread; `me` is the player's own character.
unsafe fn go_beside_the_host(world: &mut World, me: Entity, mine: Option<&PlayerState>, views: &[View], now: f64) {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        match world.beside {
            Beside::Done => {}
            Beside::NotYet { since_ms } => {
                if !victory_online::beside_the_host() {
                    world.beside = Beside::Done;
                    return;
                }
                if since_ms == f64::MIN {
                    world.beside = Beside::NotYet { since_ms: now };
                    return;
                }
                if now - since_ms > BESIDE_GIVEN_UP_MS {
                    world.beside = Beside::Done;
                    return;
                }
                // The player's own place is read every so often; the host's
                // must be known and fresh.
                let (Some(mine), Some(host)) = (mine, views.iter().min_by_key(|v| v.id)) else {
                    return;
                };
                if mine.has(flag::IN_VEHICLE) || mine.has(flag::DEAD) {
                    return;
                }
                let there = if host.state.has(flag::IN_VEHICLE) {
                    host.state.vehicle.position
                } else {
                    host.state.position
                };
                let apart = ((mine.position[0] - there[0]).powi(2) + (mine.position[1] - there[1]).powi(2)).sqrt();
                if apart <= NEAR_ALREADY_M && (mine.position[2] - there[2]).abs() <= NEAR_ALREADY_M {
                    world.beside = Beside::Done;
                    return;
                }
                // To the host's right, facing the way the host faces.
                let heading = host.state.heading;
                let to = [
                    there[0] + BESIDE_M * heading.cos(),
                    there[1] + BESIDE_M * heading.sin(),
                    there[2] + 1.0,
                ];
                call(Native::FreezeEntityPosition, Args::new().entity(me).flag(true));
                place(me, to, heading);
                tracing::info!(host = %host.name, metres = apart as i32, "online: the player is put beside the host");
                world.beside = Beside::Held { to, since_ms: now };
            }
            Beside::Held { to, since_ms } => {
                let held = now - since_ms;
                if held < HELD_AT_LEAST_MS {
                    return;
                }
                let loaded = call(Native::HasCollisionLoadedAroundEntity, Args::new().entity(me))
                    .is_some_and(|r| r[0] & 1 != 0);
                let ground = if loaded { ground_under(to) } else { None };
                if ground.is_none() && held < HELD_AT_MOST_MS {
                    return;
                }
                // On the ground there, if it was found; else where the host
                // stood, a little above.
                if let Some(height) = ground {
                    let heading = call(Native::GetEntityHeading, Args::new().entity(me)).map_or(0.0, float_of);
                    place(me, [to[0], to[1], height + 1.0], heading);
                }
                call(Native::FreezeEntityPosition, Args::new().entity(me).flag(false));
                world.beside = Beside::Done;
            }
        }
    }
}

/// How often the world's clock and weather are told (hosting) or followed
/// (joined).
const WORLD_EVERY_MS: f64 = 1_000.0;
/// A joined game's clock is set to the host's when it is further off than
/// this, in the game's seconds (its clock runs by itself in between).
const CLOCK_SLACK_S: i32 = 90;
/// And its weather when the mix of the two types is further off than this.
const WEATHER_SLACK: f32 = 0.04;

/// The game's clock and weather as they are now.
///
/// # Safety
/// On the title's script thread.
unsafe fn world_now() -> Option<victory_online::WorldState> {
    // SAFETY (whole body): commands of the title, on its script thread; the
    // weather's command writes into the three places it is given.
    unsafe {
        let clock = |native| call(native, Args::new()).map(|r| r[0] as i32);
        let (hour, minute, second) = (
            clock(Native::GetClockHours)?,
            clock(Native::GetClockMinutes)?,
            clock(Native::GetClockSeconds)?,
        );
        let (mut weather, mut next, mut mix) = (0u32, 0u32, 0f32);
        call(
            Native::GetCurrWeatherState,
            Args::new()
                .cell(&raw mut weather as u64)
                .cell(&raw mut next as u64)
                .cell(&raw mut mix as u64),
        )?;
        ((0..24).contains(&hour) && (0..60).contains(&minute) && (0..60).contains(&second) && mix.is_finite()).then(
            || victory_online::WorldState {
                hour: hour as u8,
                minute: minute as u8,
                second: second as u8,
                weather,
                weather_next: next,
                weather_mix: mix.clamp(0.0, 1.0),
            },
        )
    }
}

/// The world's clock and weather: the host's game tells them, a joined
/// game is set to them.
///
/// # Safety
/// On the title's script thread.
unsafe fn share_world(world: &mut World) {
    // SAFETY (whole body): commands of the title, on its script thread.
    unsafe {
        match victory_online::world_part() {
            victory_online::WorldPart::None => let_weather_go(world),
            victory_online::WorldPart::Tell => {
                if let Some(now) = world_now() {
                    victory_online::tell_world(now);
                }
            }
            victory_online::WorldPart::Follow(None) => {}
            victory_online::WorldPart::Follow(Some(host)) => {
                let Some(here) = world_now() else { return };
                if here.clock_apart(&host) > CLOCK_SLACK_S {
                    // Only the time is set (the last cell off: nothing else
                    // of the game's day is touched).
                    call(
                        Native::SetClockTime,
                        Args::new()
                            .int(i32::from(host.hour))
                            .int(i32::from(host.minute))
                            .int(i32::from(host.second))
                            .flag(false),
                    );
                    if !world.weather_held {
                        tracing::info!(
                            hour = host.hour,
                            minute = host.minute,
                            "online: this game's clock and weather follow the host's"
                        );
                    }
                }
                let differs = here.weather != host.weather
                    || here.weather_next != host.weather_next
                    || (here.weather_mix - host.weather_mix).abs() > WEATHER_SLACK;
                if differs || !world.weather_held {
                    // Held: the game's own weather does not move on by
                    // itself while the host's is followed.
                    call(
                        Native::SetCurrWeatherState,
                        Args::new()
                            .cell(u64::from(host.weather))
                            .cell(u64::from(host.weather_next))
                            .float(host.weather_mix)
                            .flag(true),
                    );
                    world.weather_held = true;
                }
            }
        }
    }
}

/// Gives the weather back to the game, if it was held at a host's.
///
/// # Safety
/// On the title's script thread.
unsafe fn let_weather_go(world: &mut World) {
    if !world.weather_held {
        return;
    }
    world.weather_held = false;
    // SAFETY: commands of the title, on its script thread.
    unsafe {
        if let Some(here) = world_now() {
            call(
                Native::SetCurrWeatherState,
                Args::new()
                    .cell(u64::from(here.weather))
                    .cell(u64::from(here.weather_next))
                    .float(here.weather_mix)
                    .flag(false),
            );
        }
    }
}

/// One step of the layer's part in the world.
///
/// # Safety
/// On a thread of the title's scripts, between two of their commands.
pub(super) unsafe fn tick() {
    let mut world = WORLD.lock().unwrap_or_else(|e| e.into_inner());
    let world = &mut *world;
    // SAFETY (whole body): as this function's.
    unsafe {
        if !victory_online::active() {
            for avatar in &mut world.avatars {
                tracing::info!(player = %avatar.name, "online: is gone from here");
                avatar.remove();
            }
            world.avatars.clear();
            let_weather_go(world);
            dismiss_crowd(world);
            // No session: the others' blips go (when the layer next rides
            // on the script that keeps them).
            if !world.map.blips.is_empty() {
                show_on_map(&mut world.map, &[], victory_online::clock_ms());
            }
            // The next session starts beside its host anew.
            if let Beside::Held { .. } = world.beside
                && let Some(me) = call(Native::PlayerPedId, Args::new()).and_then(entity_of)
            {
                call(Native::FreezeEntityPosition, Args::new().entity(me).flag(false));
            }
            world.beside = Beside::NotYet { since_ms: f64::MIN };
            return;
        }
        let now = victory_online::clock_ms();
        if now - world.world_ms >= WORLD_EVERY_MS {
            world.world_ms = now;
            share_world(world);
        }
        retune(world, now);
        let tune = world.tune;
        let Some(me) = call(Native::PlayerPedId, Args::new()).and_then(entity_of) else {
            victory_online::clear_local();
            return;
        };
        let mut mine = None;
        if now - world.sampled_ms >= SAMPLE_EVERY_MS {
            world.sampled_ms = now;
            match sample(&mut world.was, &mut world.car_was, me, now) {
                Some(state) => {
                    mine = Some(state);
                    victory_online::set_local(state);
                }
                None => victory_online::clear_local(),
            }
        }
        let views = victory_online::views();
        show_on_map(&mut world.map, &views, now);
        go_beside_the_host(world, me, mine.as_ref(), &views, now);
        // What the others' games saw done to this player's stand-in is done
        // to the player here.
        let hits = victory_online::take_hits();
        if !hits.is_empty() && victory_online::fight_wanted() {
            let total: i32 = hits.iter().map(|(_, amount)| i32::from(*amount)).sum();
            if let Some(health) = call(Native::GetEntityHealth, Args::new().entity(me)).map(|r| r[0] as i32)
                && health > 0
            {
                call(
                    Native::SetEntityHealth,
                    Args::new()
                        .entity(me)
                        .int((health - total).max(0))
                        .entity([0, 0])
                        .flag(false)
                        .flag(false),
                );
                tracing::info!(by = %hits[0].0, amount = total, left = (health - total).max(0), "online: the player was hurt by another player");
            }
        }
        // Who left, or is not shown any more.
        world.avatars.retain_mut(|avatar| {
            let stays = views.iter().any(|v| v.id == avatar.player);
            if !stays {
                tracing::info!(player = %avatar.name, "online: is gone from here");
                avatar.remove();
            }
            stays
        });
        for view in &views {
            if !world.avatars.iter().any(|a| a.player == view.id) {
                world.avatars.push(Avatar::new(view));
            }
        }
        // The vehicles with a driver, for the passengers: the player's own,
        // and those of the stand-ins that drive.
        let mut seats: Vec<Seatable> = Vec::new();
        if let Some(state) = mine.filter(|s| s.has(flag::IN_VEHICLE))
            && let Some(vehicle) = vehicle_of(me)
        {
            seats.push(Seatable {
                id: vehicle,
                model: state.vehicle.model,
                at: state.vehicle.position,
            });
        }
        for view in &views {
            if let Some(avatar) = world.avatars.iter().find(|a| a.player == view.id)
                && let Some(seat) = avatar.seatable(&view.state)
            {
                seats.push(seat);
            }
        }
        for view in &views {
            if let Some(avatar) = world.avatars.iter_mut().find(|a| a.player == view.id) {
                avatar.name.clone_from(&view.name);
                avatar.update(view, me, now, &seats, &tune);
            }
        }
        // The people of the world: the host's game tells them, a joined
        // game shows them in place of its own.
        match victory_online::crowd_part() {
            victory_online::CrowdPart::None => {
                if !world.crowd.is_empty() || !world.crowd_was.is_empty() || !world.parked.is_empty() {
                    dismiss_crowd(world);
                }
            }
            victory_online::CrowdPart::Tell => {
                if now - world.crowd_ms >= CROWD_EVERY_MS
                    && let Some(here) = coords(me)
                {
                    world.crowd_ms = now;
                    tell_crowd(world, me, here, now);
                }
            }
            victory_online::CrowdPart::Follow => follow_crowd(world, me, now, &seats, &tune),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standing(at: Vec3, heading: f32) -> PlayerState {
        PlayerState {
            position: at,
            heading,
            ..PlayerState::default()
        }
    }

    const T: Tune = Tune::DEFAULT;

    #[test]
    fn a_moving_player_is_led_far_enough_that_the_stand_in_never_arrives() {
        // Walking east at 1.75 m/s, the stand-in right beside them.
        let walking = PlayerState {
            position: [10.0, 0.0, 0.0],
            velocity: [1.75, 0.0, 0.0],
            gait: Gait::Walk,
            ..PlayerState::default()
        };
        let walk = walk_for(&walking, [10.0, 0.0, 0.0], 0.0, &T).expect("a walk");
        // Sent at least 4 m ahead: more than it covers before it is told again.
        assert_eq!(walk.to, [14.0, 0.0, 0.0]);
        assert_eq!(walk.pace, 1.0);
        assert_eq!(walk.heading, ANY_HEADING);
        assert!(far(walk.to, [10.0, 0.0, 0.0]) > 1.75 * T.every_ms / 1000.0 + T.retell_m);
        // Sprinting at 7 m/s: two seconds ahead, at a sprint.
        let sprinting = PlayerState {
            velocity: [7.0, 0.0, 0.0],
            gait: Gait::Sprint,
            ..walking
        };
        let walk = walk_for(&sprinting, [10.0, 0.0, 0.0], 0.0, &T).expect("a walk");
        assert_eq!((walk.to, walk.pace), ([24.0, 0.0, 0.0], 3.0));
    }

    #[test]
    fn the_pace_follows_the_players_speed_and_makes_up_for_being_behind() {
        assert_eq!(T.pace(0.0), 0.0);
        assert_eq!(T.pace(1.75), 1.0);
        assert_eq!(T.pace(4.2), 2.0);
        assert_eq!(T.pace(7.0), 3.0);
        assert_eq!(T.pace(20.0), 3.0);
        assert!((T.pace(2.975) - 1.5).abs() < 1e-5);
        let running = PlayerState {
            position: [10.0, 0.0, 0.0],
            velocity: [4.2, 0.0, 0.0],
            gait: Gait::Run,
            ..PlayerState::default()
        };
        let pace = |x: f32| walk_for(&running, [x, 0.0, 0.0], 0.0, &T).expect("a walk").pace;
        assert_eq!(pace(10.0), 2.0);
        // Two metres behind along their way: faster; two ahead: slower.
        assert_eq!(pace(8.0), 2.75);
        assert_eq!(pace(12.0), 1.5);
        // Far behind: a sprint, never more.
        assert_eq!(pace(0.0), 3.0);
        // Beside them, off their way: neither.
        assert_eq!(walk_for(&running, [10.0, 3.0, 0.0], 0.0, &T).expect("a walk").pace, 2.0);
    }

    #[test]
    fn a_standing_player_is_met_and_faced() {
        let still = standing([10.0, 0.0, 0.0], 1.5);
        // There, facing right: nothing to do.
        assert_eq!(walk_for(&still, [10.1, 0.0, 0.0], 1.55, &T), None);
        // There, facing wrong: turn.
        let turn_to = walk_for(&still, [10.1, 0.0, 0.0], 3.5, &T).expect("a turn");
        assert_eq!((turn_to.to, turn_to.heading), ([10.0, 0.0, 0.0], 1.5));
        // A step away: walk the rest. Well away: run it.
        assert_eq!(walk_for(&still, [9.0, 0.0, 0.0], 1.5, &T).expect("a walk").pace, 1.0);
        assert_eq!(walk_for(&still, [4.0, 0.0, 0.0], 1.5, &T).expect("a walk").pace, 2.0);
        // Starting to move, no speed yet: led the way they face (north).
        let starting = PlayerState {
            gait: Gait::Walk,
            heading: 0.0,
            ..still
        };
        let walk = walk_for(&starting, [10.0, 0.0, 0.0], 0.0, &T).expect("a walk");
        assert!((walk.to[1] - 4.0).abs() < 1e-5 && (walk.to[0] - 10.0).abs() < 1e-5, "{:?}", walk.to);
    }

    #[test]
    fn a_walk_is_told_again_only_when_it_changed() {
        let a = Walk {
            to: [0.0; 3],
            pace: 2.0,
            heading: ANY_HEADING,
        };
        assert!(worth_telling(None, &a, &T));
        assert!(!worth_telling(Some(&a), &Walk { to: [1.0, 0.0, 0.0], ..a }, &T));
        assert!(worth_telling(Some(&a), &Walk { to: [2.0, 0.0, 0.0], ..a }, &T));
        assert!(worth_telling(Some(&a), &Walk { pace: 2.25, ..a }, &T));
        // From moving to stopping (told at once), and a turn on the spot.
        let stop = Walk { heading: 1.5, ..a };
        assert!(worth_telling(Some(&a), &stop, &T) && changes_kind(Some(&a), &stop));
        assert!(!changes_kind(Some(&a), &Walk { pace: 3.0, ..a }) && !changes_kind(None, &a));
        assert!(!worth_telling(Some(&stop), &Walk { heading: 1.6, ..stop }, &T));
        assert!(worth_telling(Some(&stop), &Walk { heading: 2.3, ..stop }, &T));
    }

    #[test]
    fn the_tuning_file_changes_what_it_names() {
        let tune = Tune::DEFAULT.with("lead_s = 3\nwarp_m=25\n# a note\nnot_a_name=1\nrun_ms=fast\n");
        assert_eq!((tune.lead_s, tune.warp_m), (3.0, 25.0));
        assert_eq!(
            Tune {
                lead_s: T.lead_s,
                warp_m: T.warp_m,
                ..tune
            },
            T
        );
        assert_eq!(Tune::DEFAULT.with(""), T);
    }

    #[test]
    fn the_walk_record_is_laid_out_as_the_title_reads_it() {
        let cells = walk_cells(&Walk {
            to: [1.0, 2.0, 3.0],
            pace: 2.0,
            heading: ANY_HEADING,
        });
        let bytes: Vec<u8> = cells.iter().flat_map(|c| c.to_le_bytes()).collect();
        let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!((f(0), f(4), f(8), f(12)), (1.0, 2.0, 3.0, 0.0));
        assert_eq!(f(0x10), 2.0);
        assert_eq!(i32::from_le_bytes(bytes[0x14..0x18].try_into().unwrap()), -1);
        assert_eq!(bytes[0x18], 0);
        assert_eq!(f(0x20), 40_000.0);
        // No entity and no point to face.
        assert!(bytes[0x24..0x34].iter().all(|b| *b == 0));
        assert!(bytes[0x40..0x50].iter().all(|b| *b == 0));
    }

    #[test]
    fn a_vehicle_is_pulled_to_where_it_should_be() {
        let want = VehicleState {
            position: [10.0, 0.0, 0.0],
            velocity: [20.0, 0.0, 0.0],
            ..VehicleState::default()
        };
        assert_eq!(steer(&want, [10.0, 0.0, 0.0], &T), [20.0, 0.0, 0.0]);
        assert_eq!(steer(&want, [9.0, 0.5, 0.0], &T), [24.0, -2.0, 0.0]);
    }

    #[test]
    fn speed_is_the_way_gone_between_two_readings() {
        let mut was = None;
        assert_eq!(speed(&mut was, 1000.0, [0.0; 3]), [0.0; 3]);
        assert_eq!(speed(&mut was, 1050.0, [0.5, 0.0, 0.0]), [10.0, 0.0, 0.0]);
        // A jump (a new place after a loading screen) is no speed.
        assert_eq!(speed(&mut was, 1100.0, [500.0, 0.0, 0.0]), [0.0; 3]);
        // Nor is a long pause.
        assert_eq!(speed(&mut was, 5000.0, [501.0, 0.0, 0.0]), [0.0; 3]);
    }

    #[test]
    fn headings_are_compared_the_short_way() {
        let apart = |a: f32, b: f32| turn(a.to_radians(), b.to_radians()).to_degrees();
        assert!((apart(350.0, 10.0) - 20.0).abs() < 1e-3);
        assert!((apart(10.0, 350.0) - 20.0).abs() < 1e-3);
        assert!((apart(0.0, 180.0) - 180.0).abs() < 1e-3);
    }
}
