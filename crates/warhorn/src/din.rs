//! What can be heard in a scene: steps, horses, weapons, wounds and voices.
//! The names of the sounds are those that every module has for the engine. When
//! each is played, and how often, is an estimate.

// Systems take what they need.
#![allow(clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use warhorn_audio::{Bank, Place, Voices};
use warhorn_data::Module;
use warhorn_mission::battle::moves::Style;
use warhorn_mission::battle::{Act, Battle, DamageKind, Event, Fate, Fighter};
use warhorn_mission::fight::Fight;
use warhorn_mission::walker::Walker;
use warhorn_mission::{Catalog, Hum, SceneEntity};
use warhorn_render::particles::Particles;
use warhorn_world::cues::Fall;

/// Item flags: a weapon that strikes, and one that parries, like wood.
const WOODEN_BLOW: i64 = 0x2_0000;
const WOODEN_GUARD: i64 = 0x4_0000;
/// Armor from which it sounds like metal.
const MAILED: f32 = 22.0;
/// Damage from which a wound is a bad one.
const STRONG: f32 = 25.0;
/// Steps are heard from this near.
const STEPS: f32 = 35.0;
const HOOVES: f32 = 90.0;
/// Horses that are faster than this raise dust, so many percent at a time.
const GALLOP: f32 = 5.0;
const DUST: f32 = 40.0;
/// Missiles are heard when they fly by at this distance.
const CLOSE_CALL: f32 = 3.0;
/// The most fires that can be heard at once.
const HUMS: usize = 6;
const HUM_DISTANCE: f32 = 25.0;

// The voices of a skin.
const DIES: i64 = 0;
const HURT: i64 = 1;
const GRUNTS: i64 = 2;
const YELLS: i64 = 4;
const CHEERS: i64 = 6;

/// Plays sounds by their names. Without a bank it is silent.
struct Speaker<'a> {
    bank: Option<&'a Bank>,
    voices: &'a mut Voices,
}

impl Speaker<'_> {
    fn say(&mut self, name: &str, place: Place) {
        self.softly(name, place, 1.0);
    }

    fn softly(&mut self, name: &str, place: Place, loudness: f32) {
        if let Some(sound) = self.bank.and_then(|b| b.find(name)) {
            self.voices.order(sound, place, loudness, false);
        }
    }
}

/// Small random numbers for what is not a part of the battle.
#[derive(Default)]
pub struct Dice(u32);

impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

/// The words for a weapon in the names of sounds.
fn drawn(style: Style, both_hands: bool, id: &str) -> &'static str {
    match style {
        Style::Bow => "bow",
        Style::Crossbow => "crossbow",
        Style::Knife => "dagger",
        Style::Lance => "spear",
        Style::Fist | Style::Stone | Style::Javelin => "other",
        Style::Axe => "axe",
        _ if id.contains("axe") && both_hands => "greataxe",
        _ if id.contains("axe") => "axe",
        Style::Staff => "spear",
        Style::Two => "greatsword",
        Style::One if id.contains("dagger") || id.contains("knife") => "dagger",
        Style::One => "sword",
    }
}

fn missile(style: Style) -> &'static str {
    match style {
        Style::Bow => "arrow",
        Style::Crossbow => "bolt",
        Style::Knife => "knife",
        Style::Axe => "axe",
        Style::Stone => "stone",
        _ => "javelin",
    }
}

fn is_wooden(module: &Module, item: i64, flag: i64) -> bool {
    let item = usize::try_from(item).ok().and_then(|i| module.items.get(i));
    item.is_some_and(|i| i.flags & flag != 0)
}

fn material(wooden: bool) -> &'static str {
    if wooden { "wood" } else { "metal" }
}

/// The voice of a fighter.
fn voice<'a>(module: &'a Module, fighter: &Fighter, kind: i64) -> Option<&'a str> {
    if fighter.is_horse() {
        return [DIES, HURT].contains(&kind).then_some("neigh");
    }
    let troop = usize::try_from(fighter.troop).ok()?;
    let flags = module.troops.get(troop)?.flags;
    // The low bits are the number of the skin.
    let skins = &module.skins;
    let skin = skins.get((flags & 0xf) as usize).or(skins.first())?;
    let found = skin.voices.iter().find(|(k, _)| *k == kind);
    found.map(|(_, name)| name.as_str())
}

/// The sound of a blow on a body.
fn impact(fighter: &Fighter, kind: DamageKind, wooden: bool, damage: f32) -> String {
    let strong = damage >= STRONG;
    let armor = fighter.gear.armor[1];
    if fighter.is_horse() || armor < MAILED / 3.0 {
        let kind = match kind {
            DamageKind::Cut => "cut",
            DamageKind::Pierce => "pierce",
            DamageKind::Blunt => "blunt",
        };
        return format!("man_hit_{kind}_{}", if strong { "strong" } else { "weak" });
    }
    if kind == DamageKind::Blunt && armor < MAILED {
        return "blunt_hit".to_owned();
    }
    let level = |high: bool| if high { "high" } else { "low" };
    format!(
        "{}_hit_{}_armor_{}_damage",
        if wooden { "wooden" } else { "metal" },
        level(armor >= MAILED),
        level(strong)
    )
}

/// The sounds of one event of the battle.
fn event_sounds(
    event: &Event,
    battle: &Battle,
    module: &Module,
    player: Option<usize>,
    dice: &mut Dice,
    speaker: &mut Speaker,
) {
    let fighters = &battle.fighters;
    match *event {
        Event::Hit {
            attacker,
            victim,
            damage,
            kind,
            place,
            missile,
            ..
        } => {
            let hurt = &fighters[victim];
            let at = Place::At(place);
            if missile {
                if Some(victim) == player {
                    speaker.say("player_hit_by_arrow", at);
                } else {
                    speaker.say("arrow_hit_body", at);
                }
            } else {
                let wooden = is_wooden(module, fighters[attacker].weapon().item, WOODEN_BLOW);
                speaker.say(&impact(hurt, kind, wooden, damage), at);
            }
            let cries = if hurt.is_horse() { 0.3 } else { 0.75 };
            if hurt.is_up()
                && damage >= 1.0
                && dice.unit() < cries
                && let Some(name) = voice(module, hurt, HURT)
            {
                speaker.say(name, at);
            }
        }
        Event::Blocked {
            attacker,
            victim,
            shield,
        } => {
            let (blow, guard) = (fighters[attacker].weapon(), &fighters[victim]);
            let blow = material(is_wooden(module, blow.item, WOODEN_BLOW));
            let at = Place::At(guard.chest() + guard.forward() * 0.5);
            let shield = guard.gear.shield.as_ref().filter(|_| shield);
            if let Some(shield) = shield {
                let guard = material(is_wooden(module, shield.item, WOODEN_GUARD));
                speaker.say(&format!("shield_hit_{blow}_{guard}"), at);
            } else if guard.held.is_none() {
                speaker.say("block_fist", at);
            } else {
                let guard = material(is_wooden(module, guard.weapon().item, WOODEN_GUARD));
                let name = match (blow, guard) {
                    ("wood", "wood") => "hit_wood_wood",
                    ("metal", "metal") => "hit_metal_metal",
                    _ => "hit_wood_metal",
                };
                speaker.say(name, at);
            }
        }
        Event::ShieldBroken(owner) => {
            speaker.say("shield_broken", Place::At(fighters[owner].chest()));
        }
        Event::Down { victim, .. } => {
            let fallen = &fighters[victim];
            if let Some(name) = voice(module, fallen, DIES) {
                speaker.say(name, Place::At(fallen.chest()));
            }
        }
        Event::Shot(shooter) => {
            let who = &fighters[shooter];
            let style = who.weapon().shooting;
            let name = match style {
                Style::Bow => "release_bow".to_owned(),
                Style::Crossbow => "release_crossbow".to_owned(),
                _ => format!("throw_{}", missile(style)),
            };
            speaker.say(&name, Place::At(who.eyes()));
        }
        Event::Landed { shooter, place, .. } => {
            let own = Some(shooter) == player;
            let side = if own { "outgoing" } else { "incoming" };
            let what = missile(fighters[shooter].weapon().shooting);
            speaker.say(&format!("{side}_{what}_hit_ground"), Place::At(place));
        }
        Event::PropHit { .. }
        | Event::Arrived { .. }
        | Event::ShieldHit { .. }
        | Event::Mounted { .. }
        | Event::Dismounted { .. }
        | Event::Handled { .. }
        | Event::Fled(_) => {}
    }
}

/// What a fighter did when it was last looked at.
#[derive(Clone, Copy)]
struct Seen {
    act: Act,
    time: f32,
    held: Option<usize>,
    /// How many weapons there were: one that is let go is not put back.
    arms: usize,
    /// Whether the body has hit the ground.
    lies: bool,
}

/// The sounds that begin with an act.
fn act_sounds(
    fighter: &Fighter,
    before: Option<Seen>,
    module: &Module,
    dice: &mut Dice,
    speaker: &mut Speaker,
) -> Seen {
    let mut now = Seen {
        act: fighter.act,
        time: fighter.time,
        held: fighter.held,
        arms: fighter.gear.weapons.len(),
        lies: before.is_some_and(|b| b.lies),
    };
    let Some(before) = before else {
        // Nobody can be heard who has been there all the time.
        now.lies = fighter.act == Act::Down;
        return now;
    };
    let chest = Place::At(fighter.chest());
    let begins = std::mem::discriminant(&before.act) != std::mem::discriminant(&fighter.act)
        || fighter.time < before.time;
    let weapon = fighter.weapon();
    let shoots = weapon.shot.is_some();
    let mut speak = |kind: i64, chance: f32, speaker: &mut Speaker| {
        if dice.unit() < chance
            && let Some(name) = voice(module, fighter, kind)
        {
            speaker.say(name, chest);
        }
    };
    if begins {
        now.lies = false;
        match fighter.act {
            Act::Release { .. } if !shoots => {
                speaker.say("sword_swing", chest);
                speak(GRUNTS, 0.35, speaker);
            }
            Act::Ready(_) if weapon.shooting == Style::Bow => speaker.say("pull_bow", chest),
            Act::Reload => speaker.say("reload_crossbow", chest),
            Act::Draw(next) => {
                let next = fighter.gear.weapons.get(next);
                let word = next.map_or("other", |w| word(module, w));
                speaker.say(&format!("draw_{word}"), chest);
            }
            Act::Rear => speaker.say("neigh", chest),
            _ => {}
        }
    }
    let kept = fighter.gear.weapons.len() >= before.arms;
    if before.held.is_some() && fighter.held.is_none() && fighter.is_up() && kept {
        let old = before.held.and_then(|h| fighter.gear.weapons.get(h));
        let word = old.map_or("other", |w| word(module, w));
        speaker.say(&format!("put_back_{word}"), chest);
    }
    // It takes a moment to reach the ground.
    let falls = matches!(fighter.act, Act::Down | Act::Fallen { .. });
    if falls && !now.lies && fighter.fate != Fate::Routed && fighter.time > 0.55 {
        now.lies = true;
        let ground = Place::At(fighter.feet);
        let heavy = fighter.gear.weight > 22.0;
        speaker.say(
            match (fighter.is_horse(), heavy) {
                (true, _) => "horse_body_fall_end",
                (_, true) => "body_fall_big",
                _ => "body_fall_small",
            },
            ground,
        );
    }
    now
}

fn word(module: &Module, weapon: &warhorn_mission::battle::gear::Weapon) -> &'static str {
    let item = usize::try_from(weapon.item).ok();
    let id = item.and_then(|i| module.items.get(i)).map_or("", |i| &i.id);
    let style = if weapon.shot.is_some() {
        weapon.shooting
    } else {
        weapon.style(false, false)
    };
    drawn(style, weapon.both_hands, id)
}

/// What was heard so far of the battle that is fought.
#[derive(Default)]
pub struct Heard {
    fighters: Vec<Seen>,
    missiles: HashSet<u32>,
    cheers: f32,
    seconds: f32,
}

/// The battle, just before its news is told and forgotten.
pub fn battle(
    time: Res<Time>,
    catalog: Res<Catalog>,
    fight: Option<Res<Fight>>,
    bank: Option<Res<Bank>>,
    mut voices: ResMut<Voices>,
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut heard: Local<Heard>,
    mut dice: Local<Dice>,
) {
    let (Some(fight), Some(bank)) = (fight, bank) else {
        return;
    };
    if fight.is_added() || fight.battle.seconds < heard.seconds {
        *heard = Heard::default();
    }
    heard.seconds = fight.battle.seconds;
    if fight.paused {
        return;
    }
    let (battle, module) = (&fight.battle, &catalog.module);
    let mut speaker = Speaker {
        bank: Some(&*bank),
        voices: &mut voices,
    };
    for event in &fight.news {
        event_sounds(event, battle, module, fight.player, &mut dice, &mut speaker);
    }
    for (index, fighter) in battle.fighters.iter().enumerate() {
        let before = heard.fighters.get(index).copied();
        let now = act_sounds(fighter, before, module, &mut dice, &mut speaker);
        match heard.fighters.get_mut(index) {
            Some(seen) => *seen = now,
            None => heard.fighters.push(now),
        }
    }

    let ear = camera.iter().find(|(c, _)| c.is_active);
    let ear = ear.map_or(Vec3::ZERO, |(_, place)| place.translation());
    for missile_ in &battle.missiles {
        if missile_.place.distance(ear) < CLOSE_CALL
            && Some(missile_.shooter) != fight.player
            && heard.missiles.insert(missile_.id)
        {
            let what = missile(battle.fighters[missile_.shooter].weapon().shooting);
            speaker.say(&format!("{what}_pass_by"), Place::At(missile_.place));
        }
    }

    // Those who attack shout now and then, and those who have won cheer.
    let fighting: Vec<&Fighter> = (battle.fighters.iter())
        .filter(|f| f.is_up() && !f.is_horse())
        .collect();
    let mut teams: Vec<i64> = fighting.iter().map(|f| f.team).collect();
    teams.sort_unstable();
    teams.dedup();
    let hostile = (teams.iter()).any(|a| teams.iter().any(|b| battle.are_enemies(*a, *b)));
    let had_enemies = (battle.fighters.iter())
        .any(|f| !f.is_up() && teams.iter().any(|t| battle.are_enemies(*t, f.team)));
    let (kind, often) = match (hostile, had_enemies) {
        (true, _) => (YELLS, 0.012),
        (false, true) if heard.cheers < 6.0 => {
            heard.cheers += time.delta_secs();
            (CHEERS, 0.25)
        }
        _ => return,
    };
    // A crowd of a hundred is not a hundred times as loud.
    let often = often * time.delta_secs() * (30.0 / fighting.len().max(1) as f32).min(1.0);
    for fighter in fighting {
        if Some(fighter.troop) == fight.player.map(|p| battle.fighters[p].troop) {
            continue;
        }
        let excited = kind == CHEERS || fighter.velocity.length() > 3.0;
        if excited
            && dice.unit() < often * 2.0
            && let Some(name) = voice(module, fighter, kind)
        {
            speaker.say(name, Place::At(fighter.chest()));
        }
    }
}

/// The gait of a horse, by its speed: the sound, and the way between two of
/// them.
fn gait(speed: f32) -> (&'static str, f32) {
    match speed {
        s if s < 2.2 => ("horse_walk", 0.85),
        s if s < 5.0 => ("horse_trot", 1.4),
        s if s < 8.0 => ("horse_canter", 3.2),
        _ => ("horse_gallop", 4.6),
    }
}

/// Steps and hooves.
pub fn steps(
    time: Res<Time>,
    walkers: Query<(Entity, &Walker)>,
    fight: Option<Res<Fight>>,
    ground: Option<Res<Ground>>,
    particles: Option<ResMut<Particles>>,
    bank: Option<Res<Bank>>,
    mut voices: ResMut<Voices>,
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut ways: Local<HashMap<Entity, (f32, bool)>>,
    mut dice: Local<Dice>,
) {
    let Some(ground) = ground else {
        return;
    };
    if fight.is_some_and(|f| f.paused) {
        return;
    }
    if ways.len() > walkers.iter().len() + 100 {
        ways.clear();
    }
    let ear = camera.iter().find(|(c, _)| c.is_active);
    let ear = ear.map_or(Vec3::ZERO, |(_, place)| place.translation());
    let mut particles = particles;
    let mut speaker = Speaker {
        bank: bank.as_deref(),
        voices: &mut voices,
    };
    // Everyone has moved at the same pace since the last frame.
    for (entity, walker) in walkers.iter().filter(|(_, w)| w.active) {
        let is_horse = walker.build.length > 0.0;
        let speed = walker.velocity.with_y(0.0).length();
        let distance = walker.feet.distance(ear);
        if distance > if is_horse { HOOVES } else { STEPS } {
            continue;
        }
        let (way, stood) = ways.entry(entity).or_insert((dice.unit(), true));
        let water = ground.water.filter(|level| walker.feet.y < level - 0.15);
        let stands = walker.grounded();
        let place = Place::At(walker.feet);
        if *stood != stands {
            let jumps = walker.velocity.y > 2.0;
            let name = match (stands, is_horse) {
                (true, true) => Some("horse_jump_end"),
                (true, false) => Some("jump_end"),
                (false, true) if jumps => Some("horse_jump_begin"),
                (false, false) if jumps => Some("jump_begin"),
                _ => None,
            };
            *stood = stands;
            // Rough ground is no jump.
            if let Some(name) = name.filter(|_| !stands || walker.velocity.y < -2.0) {
                let end = if water.is_some() { "_water" } else { "" };
                speaker.say(&format!("{name}{end}"), place);
            }
        }
        if !stands || speed < 0.3 {
            continue;
        }
        let (name, stride) = if is_horse {
            gait(speed)
        } else {
            let name = if ground.is_floor(walker.feet) {
                "footstep_wood"
            } else {
                "footstep_grass"
            };
            (name, 0.55 + 0.19 * speed)
        };
        *way += speed * time.delta_secs() / stride;
        if *way < 1.0 {
            continue;
        }
        *way = way.fract();
        let slow = if is_horse || speed > 2.5 { 1.0 } else { 0.5 };
        speaker.softly(
            if water.is_some() && !is_horse {
                "footstep_water"
            } else {
                name
            },
            place,
            slow,
        );
        if let (Some(level), Some(particles)) = (water, &mut particles) {
            for name in ["game_water_splash_1", "game_water_splash_2"] {
                if let Some(system) = particles.find(name) {
                    let at = walker.feet.with_y(level);
                    particles.burst(system, Transform::from_translation(at), 20.0);
                }
            }
        }
        if is_horse
            && water.is_none()
            && speed > GALLOP
            && let Some(particles) = &mut particles
        {
            let name = match ground.falls {
                Some(Fall::Snow) => "game_hoof_dust_snow",
                Some(Fall::Rain) => "game_hoof_dust_mud",
                None => "game_hoof_dust",
            };
            if let Some(system) = particles.find(name) {
                let turn = Quat::from_rotation_y(walker.yaw);
                let at = Transform::from_translation(walker.feet).with_rotation(turn);
                particles.burst(system, at, DUST);
            }
        }
        if is_horse && dice.unit() < 0.01 {
            let name = ["horse_breath", "horse_snort", "horse_low_whinny"];
            speaker.say(name[(dice.unit() * 2.99) as usize], place);
        }
    }
}

/// What people walk on in the scene that is open.
#[derive(Resource, Default)]
pub struct Ground {
    /// Rooms have floors.
    pub indoors: bool,
    pub water: Option<f32>,
    pub heights: Option<std::sync::Arc<warhorn_world::stage::Heights>>,
    pub falls: Option<Fall>,
}

impl Ground {
    /// Whether it is a floor and not the earth.
    fn is_floor(&self, feet: Vec3) -> bool {
        let earth = self.heights.as_ref().and_then(|h| h(feet.x, -feet.z));
        self.indoors || earth.is_none_or(|height| feet.y > height + 0.25)
    }
}

/// Fires and other things that never stop. Only the nearest are heard.
pub fn hums(
    hums: Query<(Entity, &Hum, &GlobalTransform), With<SceneEntity>>,
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut voices: ResMut<Voices>,
) {
    let ear = camera.iter().find(|(c, _)| c.is_active);
    let Some((_, ear)) = ear else { return };
    let mut near: Vec<_> = (hums.iter())
        .map(|(entity, hum, place)| (place.translation().distance(ear.translation()), entity, hum))
        .filter(|(distance, ..)| *distance < HUM_DISTANCE)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, entity, hum) in near.into_iter().take(HUMS) {
        let Ok(sound) = usize::try_from(hum.sound) else {
            continue;
        };
        if !voices.plays(sound, Place::On(entity)) {
            voices.order(sound, Place::On(entity), 1.0, hum.looping);
        }
    }
}

/// Reads the sounds of a battle before they are needed.
pub fn prepare(bank: &mut Bank) {
    const USUAL: [&str; 24] = [
        "footstep_grass",
        "footstep_wood",
        "horse_walk",
        "horse_trot",
        "horse_canter",
        "horse_gallop",
        "sword_swing",
        "man_hit",
        "man_die",
        "man_grunt",
        "man_yell",
        "neigh",
        "arrow_hit_body",
        "release_bow",
        "release_crossbow",
        "pull_bow",
        "draw_sword",
        "hit_metal_metal",
        "hit_wood_metal",
        "shield_hit_metal_wood",
        "metal_hit_low_armor_low_damage",
        "metal_hit_high_armor_low_damage",
        "body_fall_small",
        "body_fall_big",
    ];
    for name in USUAL {
        if let Some(sound) = bank.find(name) {
            bank.prepare(sound);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warhorn_mission::battle::gear::{Gear, Talent};

    #[test]
    fn horses_have_four_gaits() {
        let names: Vec<_> = [1.0, 3.0, 6.0, 12.0].map(|s| gait(s).0).into();
        assert_eq!(
            names,
            ["horse_walk", "horse_trot", "horse_canter", "horse_gallop"]
        );
    }

    #[test]
    fn armor_can_be_heard() {
        let sound = |armor: f32, damage: f32| {
            let gear = Gear {
                armor: [armor; 3],
                ..Gear::default()
            };
            let fighter = Fighter::new(Talent::default(), gear, 0, Vec3::ZERO, 0.0);
            impact(&fighter, DamageKind::Cut, false, damage)
        };
        assert_eq!(sound(0.0, 10.0), "man_hit_cut_weak");
        assert_eq!(sound(15.0, 30.0), "metal_hit_low_armor_high_damage");
        assert_eq!(sound(50.0, 5.0), "metal_hit_high_armor_low_damage");
    }
}
