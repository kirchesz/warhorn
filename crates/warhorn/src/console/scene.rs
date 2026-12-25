//! Commands about the scene and those who are in it.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};
use warhorn_data::Module;
use warhorn_mission::battle::mind::Mind;
use warhorn_mission::battle::moves::Way;
use warhorn_mission::battle::rules::{Landing, RUN};
use warhorn_mission::battle::{Aiming, Fate, Fighter, Forced, MOUNT_REACH, Ridden, Saddle, Turn};
use warhorn_mission::fight::Fight;
use warhorn_mission::inspect::strike;
use warhorn_mission::nav::Paths;
use warhorn_mission::props::{self, Campaign, from_bevy, standing};
use warhorn_mission::things::REACH;
use warhorn_mission::walker::angle_between;
use warhorn_render::library::Library;
use warhorn_render::particles::{Emitter, Particles};
use warhorn_render::to_bevy_vec;
use warhorn_world::agents::{Blow, order};
use warhorn_world::camera::Camera as Directed;
use warhorn_world::listing;
use warhorn_world::modifiers;
use warhorn_world::overlays::Kind;

use super::draw::{KINDS, Overlays, whereabouts};
use super::engine::place;
use super::{
    Answer, Command, Console, change, cut, look, machine, machine_mut, need, need_module, number,
};
use crate::battle::{Look, SceneCamera};
use crate::scene_mouse::SceneMouse;

pub const COMMANDS: &[Command] = &[
    look("scene", "", "where we are and what is there", scene),
    look(
        "battle",
        "",
        "the sides, their losses and their orders",
        battle,
    ),
    look(
        "agents",
        "[name]",
        "everyone in the scene, the nearest first",
        agents,
    ),
    look("agent", "[number]", "what someone does and thinks", agent),
    look(
        "gauge",
        "[number]",
        "how hard and fast someone strikes, shoots and runs, and why",
        gauge,
    ),
    look(
        "riders",
        "[number]",
        "how horses spend their time, and what the first of them do",
        riders,
    ),
    look(
        "tactics",
        "",
        "what scripts have told the groups and single fighters",
        tactics,
    ),
    look(
        "archers",
        "",
        "whom missiles have hit, and what keeps archers from shooting",
        archers,
    ),
    look("props", "[name]", "the props that scripts know", props),
    look(
        "overlays",
        "[words]",
        "what is shown over the scene, where, and who has the mouse",
        overlays,
    ),
    change(
        "click",
        "<overlay> [value]",
        "presses what is shown over the scene, as the mouse would",
        click,
    ),
    look(
        "outdoors",
        "",
        "the textures of the ground and the sky, and what was replaced",
        outdoors,
    ),
    look(
        "ahead",
        "",
        "the solid thing in the middle of the view",
        ahead,
    ),
    look("particles", "", "what is in the air", particles),
    look(
        "place",
        "",
        "shows or hides the name of the scene and the position",
        toggle_place,
    ),
    look("draw", "[what|off]", "shows what cannot be seen", draw),
    change(
        "burst",
        "<particles> [percent]",
        "particles before the eyes",
        burst,
    ),
    change(
        "still",
        "",
        "stops everyone but the player, or lets them go on",
        still,
    ),
    change("heal", "[number]", "gives full health", heal),
    change(
        "director",
        "[off]",
        "the camera and the color that scripts have, or takes them away",
        director,
    ),
    change(
        "mount",
        "[number] [horse]",
        "lets someone get on a horse that stands next to them",
        mount,
    ),
    change(
        "dismount",
        "[number]",
        "lets a rider get off the horse",
        dismount,
    ),
    change("kill", "<number|enemies>", "strikes someone down", kill),
    look("things", "", "the items that lie in the scene", things),
    change(
        "drop",
        "[number]",
        "lets someone drop what they hold",
        drop_held,
    ),
    change(
        "pickup",
        "[number] [thing]",
        "lets someone take up an item that lies next to them, see `things`",
        pickup,
    ),
    change("kick", "[number]", "lets someone kick", kick),
    change(
        "mode",
        "[number]",
        "turns the weapon in the hand into its other form",
        mode,
    ),
    change(
        "face",
        "<x y z>",
        "turns the player and the view towards a place",
        face,
    ),
    change(
        "strike",
        "<prop> [damage]",
        "lets the player hit a scene prop, see `props`",
        strike_prop,
    ),
    change(
        "teleport",
        "<x y z|entry number>",
        "moves the player",
        teleport,
    ),
];

const NO_FIGHT: &str = "there is no scene with people";

fn scene(app: &mut World, _: &[&str]) -> Answer {
    let machine = machine(app)?;
    let world = &machine.host;
    let stage = &world.stage;
    let id = listing::called(&world.module, listing::SCENE, stage.scene.unwrap_or(-1));
    if stage.scene.is_none() {
        return Err("no scene is open".to_owned());
    }
    let field = &stage.field;
    let mission = match world.realm.mission.template {
        Some(mission) => listing::called(&world.module, listing::MISSION, mission),
        None => "no mission".to_owned(),
    };
    let mut out = vec![
        format!("{id}, {mission}, {:.1} s", field.seconds),
        format!(
            "{} props, {} agents, {} entry points",
            stage.props.len(),
            stage.agents.len(),
            field.entries.len()
        ),
    ];
    let flags = [
        (field.peaceful, "nobody fights"),
        (field.silent, "nobody talks"),
        (field.finish.is_some(), "it is about to end"),
        (field.question.is_some(), "a question waits"),
    ];
    out.extend(flags.iter().filter(|f| f.0).map(|f| f.1.to_owned()));
    if let Some(shown) = world.ui.presentation.as_ref().filter(|p| p.over_scene) {
        let name = listing::called(&world.module, listing::PRESENTATION, shown.id);
        let words = shown.overlays.iter().filter(|o| o.visible);
        let words: Vec<&str> = words.map(|o| o.text.as_str()).collect();
        out.push(format!("{name} over the scene: {}", words.join(" / ")));
    }
    if let Some(paths) = app.get_resource::<Paths>() {
        let regions: std::collections::BTreeSet<usize> = paths.faces().map(|f| f.1).collect();
        let faces = paths.faces().count();
        let count = regions.len();
        out.push(match faces {
            0 => "no faces to walk on: everyone goes straight".to_owned(),
            _ => format!("{faces} faces to walk on, in {count} regions"),
        });
    }
    if let Some(fight) = app.get_resource::<Fight>() {
        if let Some(player) = fight.player {
            let feet = fight.battle.fighters[player].feet;
            out.push(format!("the player is #{player}, at {}", place(feet)));
        }
        let state = match &fight.mission.outcome {
            Some(outcome) => format!("over: {outcome:?}"),
            None if fight.paused => "stands still behind a screen".to_owned(),
            None => "goes on".to_owned(),
        };
        out.push(state);
    }
    Ok(out.join("\n"))
}

fn order_name(what: i64) -> &'static str {
    match what {
        order::HOLD => "hold",
        order::FOLLOW => "follow",
        order::CHARGE => "charge",
        order::ADVANCE => "advance",
        order::FALL_BACK => "fall back",
        order::STAND_GROUND => "stand ground",
        order::RETREAT => "retreat",
        _ => "something else",
    }
}

fn battle(app: &mut World, _: &[&str]) -> Answer {
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let battle = &fight.battle;
    let mut out = vec![format!(
        "{:.1} s, {} missiles fly{}",
        battle.seconds,
        battle.missiles.len(),
        if battle.still {
            ", all stand still"
        } else {
            ""
        }
    )];
    let people = || battle.fighters.iter().filter(|f| !f.is_horse());
    let mut teams: Vec<i64> = people().map(|f| f.team).collect();
    teams.sort();
    teams.dedup();
    for team in teams {
        let count = |fate: Fate| {
            people()
                .filter(|f| f.team == team && f.fate == fate)
                .count()
        };
        let kills: u32 = people().filter(|f| f.team == team).map(|f| f.kills).sum();
        let runs = people().filter(|f| f.team == team && f.is_up() && f.fleeing);
        out.push(format!(
            "team {team}: {} fight, {} of them flee; {} wounded, {} dead, {} gone; {kills} kills",
            count(Fate::Fighting),
            runs.count(),
            count(Fate::Wounded),
            count(Fate::Dead),
            count(Fate::Routed)
        ));
        let orders = usize::try_from(team)
            .ok()
            .and_then(|t| battle.orders.get(t));
        for (division, name) in ["infantry", "archers", "cavalry"].iter().enumerate() {
            let own = people().filter(|f| f.team == team && f.division == division as i64);
            let count = own.filter(|f| f.is_up()).count();
            let orders = orders.and_then(|o| o.get(division));
            if let Some(orders) = orders.filter(|_| count > 0) {
                let fire = if orders.hold_fire { ", hold fire" } else { "" };
                let what = order_name(orders.movement);
                out.push(format!("  {count:>4} {name}: {what}{fire}"));
            }
        }
    }
    if fight.mission.hears_hits() {
        let hits = fight.mission.hits;
        out.push(format!(
            "scripts were asked about {} hits, changed {} and set hit points at {}",
            hits.asked, hits.changed, hits.wounded
        ));
        if let Some([victim, attacker, damage, became]) = hits.last {
            out.push(format!(
                "  the last one changed: #{victim} by #{attacker}, {damage} became {became}"
            ));
        }
    }
    let slow = fight.mission.slow_triggers();
    if slow > 0 {
        out.push(format!("{slow} long triggers go on over several ticks"));
    }
    if let Ok(machine) = machine(app) {
        let field = &machine.host.stage.field;
        for (team, about) in field.teams.iter().enumerate().take(2) {
            let (left, strength) = (about.reserves.len(), about.strength);
            if left > 0 {
                out.push(format!("side {team}: {left} wait, {strength} at a time"));
            }
        }
    }
    Ok(out.join("\n"))
}

fn archers(app: &mut World, _: &[&str]) -> Answer {
    let battle = &need::<Fight>(app, NO_FIGHT)?.battle;
    let mut teams: Vec<i64> = battle.fighters.iter().map(|f| f.team).collect();
    teams.sort_unstable();
    teams.dedup();
    let mut out = Vec::new();
    for team in teams {
        let hits = battle.volleys.get(&team).copied().unwrap_or_default();
        let now = battle.archers(team);
        if hits.shot == 0 && now.is_empty() {
            continue;
        }
        let now: Vec<String> = (now.iter())
            .map(|(aiming, count)| {
                let words = match aiming {
                    Aiming::Free => "can shoot",
                    Aiming::Hindered => "wait for friends in the way",
                    Aiming::Hidden => "see no enemy",
                    Aiming::Far => "are too far away",
                    Aiming::NoEnemy => "have nobody to shoot at",
                    Aiming::HoldsFire => "hold their fire",
                    Aiming::Melee => "hold another weapon",
                    Aiming::Empty => "have nothing left",
                };
                format!("{count} {words}")
            })
            .collect();
        out.push(format!(
            "team {team}: {} shots, {} hit enemies, {} their own side; now {}",
            hits.shot,
            hits.enemies,
            hits.friends,
            now.join(", ")
        ));
    }
    if out.is_empty() {
        return Err("nobody here can shoot".to_owned());
    }
    Ok(out.join("\n"))
}

/// Riders that are listed one by one unless someone asks for more.
const RIDERS: usize = 8;

fn riders(app: &mut World, words: &[&str]) -> Answer {
    let count = words.first().map_or(Ok(RIDERS), |w| number(w))?;
    let battle = &need::<Fight>(app, NO_FIGHT)?.battle;
    let all = &battle.fighters;
    let horses = || all.iter().filter(|f| f.is_horse());
    let mut teams: Vec<i64> = horses().map(|f| f.team).collect();
    teams.sort_unstable();
    teams.dedup();
    if teams.is_empty() {
        return Err("nobody rides here".to_owned());
    }
    let mut out = Vec::new();
    for team in teams {
        let own = || horses().filter(|f| f.team == team);
        let sum = |part: fn(&Ridden) -> f32| own().map(|h| part(&h.ridden)).sum::<f32>();
        let (ahead, back, slow) = (sum(|r| r.ahead), sum(|r| r.back), sum(|r| r.slow));
        let whole = (ahead + back + slow).max(1e-3) / 100.0;
        let ridden = own().filter(|h| h.is_up() && h.partner.is_some());
        let speeds: Vec<f32> = ridden.map(|h| h.velocity.length()).collect();
        let fast = speeds.iter().sum::<f32>() / speeds.len().max(1) as f32;
        out.push(format!(
            "team {team}: {} ride, {fast:.1} m/s; time ahead {:.0}%, slow {:.0}%, back {:.0}%; \
             turning {:.0}%",
            speeds.len(),
            ahead / whole,
            slow / whole,
            back / whole,
            sum(|r| r.turns) / whole,
        ));
    }
    let ridden = (all.iter().enumerate()).filter(|(_, f)| f.is_rider() && f.is_up());
    out.extend(ridden.take(count).map(|(index, rider)| {
        let horse = rider.partner.map_or(rider, |h| &all[h]);
        let turn = angle_between(horse.yaw, rider.wish.heading).to_degrees();
        let along = horse.velocity.dot(horse.forward());
        let mind = rider
            .mind
            .as_ref()
            .map_or("the player".to_owned(), Mind::describe);
        format!(
            "#{index} team {}: {along:.1} of {:.1} m/s, turns by {turn:.0}, {:?}; {mind}",
            rider.team, rider.wish.ride, rider.act
        )
    }));
    Ok(out.join("\n"))
}

fn tactics(app: &mut World, _: &[&str]) -> Answer {
    let battle = &need::<Fight>(app, NO_FIGHT)?.battle;
    let people = || (battle.fighters.iter()).filter(|f| f.is_up() && !f.is_horse());
    let mut groups: Vec<(i64, i64)> = people().map(|f| (f.team, f.division)).collect();
    groups.sort_unstable();
    groups.dedup();
    let mut out = Vec::new();
    for (team, division) in groups {
        let men: Vec<&Fighter> = people()
            .filter(|f| (f.team, f.division) == (team, division))
            .collect();
        let middle = men.iter().map(|f| f.feet).sum::<Vec3>() / men.len() as f32;
        let wide = men.iter().map(|f| f.feet.distance(middle)).sum::<f32>() / men.len() as f32;
        let mut line = format!(
            "team {team}, group {division}: {} around {}, {wide:.1} m from the middle",
            men.len(),
            place(middle)
        );
        let orders = usize::try_from(team)
            .ok()
            .and_then(|t| battle.orders.get(t));
        let orders = orders.and_then(|o| o.get(usize::try_from(division).ok()?));
        if let Some(orders) = orders {
            line += &format!("; {}", order_name(orders.movement));
            if let Some(at) = orders.place {
                line += &format!(" at {}", place(to_bevy_vec(at.origin)));
            }
            for (is, word) in [(orders.hold_fire, "hold fire"), (orders.blunt, "blunt")] {
                line += &if is {
                    format!(", {word}")
                } else {
                    String::new()
                };
            }
        }
        out.push(line);
        let count = |test: fn(&Fighter) -> bool| men.iter().filter(|f| test(f)).count();
        let told = [
            (count(|f| f.errand.is_some()), "sent somewhere"),
            (
                count(|f| matches!(f.forced, Some(Forced::Guard { .. }))),
                "told to guard",
            ),
            (
                count(|f| matches!(f.forced, Some(Forced::Strike { .. }))),
                "told to strike",
            ),
            (count(|f| f.chosen > 0.0), "given a weapon"),
            (count(|f| f.speed_limit.is_some()), "with a speed limit"),
            (count(|f| f.haste != 1.0), "with another pace"),
            (
                count(|f| f.horse_haste != 1.0),
                "with another pace of the horse",
            ),
            (count(|f| f.always_attacks), "always attack"),
            (count(|f| f.fleeing), "flee"),
        ];
        let told = told.iter().filter(|(count, _)| *count > 0);
        let told: Vec<String> = told.map(|(n, what)| format!("{n} {what}")).collect();
        if !told.is_empty() {
            out.push(format!("  {}", told.join(", ")));
        }
    }
    Ok(out.join("\n"))
}

/// The eyes of the player, or the camera if there is no player.
pub fn eyes(app: &mut World) -> Option<Transform> {
    let mut camera = app.query_filtered::<&Transform, With<SceneCamera>>();
    if let Ok(found) = camera.single(app) {
        return Some(*found);
    }
    let mut any = app.query_filtered::<(&Transform, &Camera), With<Camera3d>>();
    let found = any.iter(app).find(|(_, camera)| camera.is_active);
    found.map(|(transform, _)| *transform)
}

pub fn name(module: &warhorn_data::Module, fighter: &Fighter) -> String {
    match &fighter.steed {
        Some(steed) => listing::called(module, listing::ITEM, steed.item),
        None => listing::called(module, listing::TROOP, fighter.troop),
    }
}

fn agents(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let from = eyes(app).map_or(Vec3::ZERO, |e| e.translation);
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let wanted = words.join(" ").to_lowercase();
    let all = fight.battle.fighters.iter().enumerate();
    let mut found: Vec<(f32, String)> = all
        .map(|(index, fighter)| (index, fighter, name(&module, fighter)))
        .filter(|(.., name)| name.to_lowercase().contains(&wanted))
        .map(|(index, fighter, name)| {
            let far = fighter.feet.distance(from);
            let state = match fighter.fate {
                Fate::Fighting => format!("{:?}", fighter.act),
                fate => format!("{fate:?}"),
            };
            let text = format!(
                "{index:>4} {far:>7.1} {:>4} {:>4.0}/{:<4.0} {name}: {state}",
                fighter.team, fighter.health, fighter.full
            );
            (far, text)
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    if found.is_empty() {
        return Err("nobody like that is here".to_owned());
    }
    let mut out = vec!["   #    away team  health".to_owned()];
    out.extend(found.into_iter().map(|(_, text)| text));
    Ok(cut(out, 60))
}

/// The number of a fighter, or that of the player.
fn who(fight: &Fight, word: Option<&&str>) -> Result<usize, String> {
    let index = match word {
        Some(word) => number(word.trim_start_matches('#'))?,
        None => fight
            .player
            .ok_or("the player is not here; which number?")?,
    };
    let there = index < fight.battle.fighters.len();
    there
        .then_some(index)
        .ok_or_else(|| format!("there is no #{index}"))
}

fn agent(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let index = who(fight, words.first())?;
    let fighter = &fight.battle.fighters[index];
    let player = if fight.player == Some(index) {
        ", the player"
    } else {
        ""
    };
    let mut out = vec![
        format!(
            "#{index} {}{player}, team {}, division {}, {:?}",
            name(&module, fighter),
            fighter.team,
            fighter.division,
            fighter.fate
        ),
        format!(
            "at {}, turned {:.0} degrees, {:.1} m/s, health {:.0} of {:.0}, {} kills",
            place(fighter.feet),
            fighter.yaw.to_degrees(),
            fighter.velocity.length(),
            fighter.health,
            fighter.full,
            fighter.kills
        ),
        format!("does {:?} for {:.2} s", fighter.act, fighter.time),
    ];
    if let Some(partner) = fighter.partner {
        let what = if fighter.is_horse() {
            "carries"
        } else {
            "rides"
        };
        out.push(format!("{what} #{partner}"));
    }
    // The state of each piece that has one.
    let person = app.get_resource::<Campaign>().and_then(|c| {
        let troop = c.0.host.stage.agents.get(index)?.troop;
        c.0.host.troop(troop).ok()
    });
    let state = |item: i64| {
        let modifier = person.map_or(0, |p| modifiers::state_of(p, item));
        let found = usize::try_from(modifier).ok().filter(|m| *m > 0);
        let found = found.and_then(|m| module.item_modifiers.get(m));
        found.map_or_else(String::new, |m| format!(" ({})", m.id))
    };
    for (at, weapon) in fighter.gear.weapons.iter().enumerate() {
        let hand = if fighter.held == Some(at) {
            "in the hand"
        } else {
            "ready"
        };
        let id = listing::called(&module, listing::ITEM, weapon.item);
        let feed = fighter.gear.ammunition.get(at).and_then(Option::as_ref);
        let left = feed.map_or_else(String::new, |f| format!(", {} of {}", f.left, f.full));
        let harm = |way: Option<warhorn_mission::battle::rules::Harm>| {
            way.map_or_else(|| "-".to_owned(), |h| format!("{:.0}", h.amount))
        };
        let shot = weapon.shot.as_ref().map(|s| s.harm);
        let deals = match shot {
            Some(shot) if fighter.held == Some(at) => format!(
                "shoots {}, drawn {:.0}%",
                harm(Some(shot)),
                fight.battle.drawn(index) * 100.0
            ),
            Some(shot) => format!("shoots {}", harm(Some(shot))),
            None => format!(
                "swing {}, thrust {}",
                harm(weapon.swing),
                harm(weapon.thrust)
            ),
        };
        out.push(format!(
            "  {id}{}, {deals}, speed {:.0}, {:.2} m, {hand}{left}",
            state(weapon.item),
            weapon.speed * 100.0,
            weapon.reach
        ));
    }
    if let Some(shield) = &fighter.gear.shield {
        let id = listing::called(&module, listing::ITEM, shield.item);
        out.push(format!(
            "  {id}{}, {:.0} of {:.0}, resistance {:.0}",
            state(shield.item),
            shield.hit_points,
            shield.full,
            shield.resistance
        ));
    }
    if let Some(steed) = &fighter.steed {
        out.push(format!(
            "  {}{}: armor {:.0}, charge {:.0}, {:.1} m/s",
            listing::called(&module, listing::ITEM, steed.item),
            state(steed.item),
            steed.armor,
            steed.charge,
            steed.top
        ));
    }
    if !fighter.is_horse() {
        let [head, body, legs] = fighter.gear.armor;
        out.push(format!(
            "armor {head:.0} {body:.0} {legs:.0}, weight {:.1}, pace {:.2}, spread {:.3}",
            fighter.gear.weight,
            fighter.pace(&fight.battle.rules),
            fighter.spread()
        ));
        out.push(format!("wants {:?}", fighter.wish));
    }
    if let Some((post, _)) = fighter.post {
        out.push(format!("belongs at {}", place(post)));
    }
    if let Some((to, fights)) = fighter.errand {
        let how = if fights { "" } else { ", without a fight" };
        out.push(format!("a script sent it to {}{how}", place(to)));
    }
    if fighter.fleeing {
        out.push("flees".to_owned());
    }
    if let Some(mind) = &fighter.mind {
        out.push(format!("thinks: {}", mind.describe()));
    }
    Ok(out.join("\n"))
}

/// The limits of a rider, and what they make of the way they look now, which
/// is `turned` from the horse.
fn from_the_saddle(fighter: &Fighter, turned: f32) -> Vec<String> {
    let side = |angle: f32| if angle < 0.0 { "right" } else { "left" };
    let limits = |turn: Turn| {
        let [left, right] = turn.arc.map(f32::to_degrees);
        format!("{left:.0}/{right:.0}")
    };
    let mut out = Vec::new();
    if fighter.weapon().is_melee() {
        let couched = if fighter.weapon().couches {
            format!(", couched {}", limits(Turn::couched()))
        } else {
            String::new()
        };
        out.push(format!(
            "  from the saddle, degrees left/right of the horse: thrust {}, swings {}, from \
             above and blocks {} (the weapon turns two thirds of it){couched}",
            limits(Turn::blow(Way::Thrust)),
            limits(Turn::blow(Way::Left)),
            limits(Turn::block()),
        ));
    }
    let now = fighter.turn().map_or_else(
        || "nothing turns them from the horse".to_owned(),
        |turn| {
            let [chest, weapon] = [turn.limit(turned) * turn.chest, turn.weapon(turned)];
            let held = if turn.reaches(turned) {
                ""
            } else {
                ", held at the limit"
            };
            format!(
                "chest {:.0} to the {}, weapon {:.0} to the {}{held}",
                chest.abs().to_degrees(),
                side(chest),
                weapon.abs().to_degrees(),
                side(weapon),
            )
        },
    );
    out.push(format!(
        "  looks {:.0} to the {} of the horse: {now}",
        turned.abs().to_degrees(),
        side(turned),
    ));
    out
}

/// The laws of `docs/specs/combat.md`, applied to one fighter.
fn gauge(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let index = who(fight, words.first())?;
    let (battle, fighter) = (&fight.battle, &fight.battle.fighters[index]);
    if fighter.is_horse() {
        return Err("a horse has no weapon".to_owned());
    }
    let (rules, talent, weapon) = (&battle.rules, &fighter.talent, fighter.weapon());
    let id = match weapon.item {
        item if item < 0 => "bare hands".to_owned(),
        item => listing::called(&module, listing::ITEM, item),
    };
    let mut out = vec![format!(
        "#{index} {} with {id}: strength {:.0}, agility {:.0}, proficiency {:.0}",
        name(&module, fighter),
        talent.strength,
        talent.agility,
        talent.proficiency(weapon)
    )];
    let marks = [
        (weapon.both_hands, "for both hands"),
        (weapon.breaks_shields, "breaks shields"),
        (
            weapon.shield_penalty,
            "penalty with a shield (changes nothing)",
        ),
        (!weapon.on_horseback, "not on horseback"),
    ];
    let marks: Vec<&str> = marks.iter().filter(|m| m.0).map(|m| m.1).collect();
    if !marks.is_empty() {
        out.push(format!("  {}", marks.join(", ")));
    }
    let quick = battle.quickness(index);
    let grip = fighter.grip().map_or_else(String::new, |grip| {
        let (harm, slow) = (grip.harm(), grip.slowness());
        format!(", awkward in one hand: harm x{harm:.2}, speed -{slow:.2}")
    });
    out.push(format!(
        "moves it at x{quick:.2} (rating {:.2}, speed of combat {}){grip}",
        weapon.speed, battle.favors.combat_speed
    ));
    for way in fighter.ways() {
        let motion = (battle.moves).blow(fighter.style(), way, fighter.is_rider());
        let (ready, release) = (motion.ready / quick, motion.release / quick);
        let Some(harm) = battle.harm(index, way).filter(|_| weapon.is_melee()) else {
            out.push(format!("  ready after {ready:.2} s"));
            continue;
        };
        out.push(format!(
            "  {way:?}: {:.0} {:?} in the middle of the strike, ready after {ready:.2} s, \
             strikes for {release:.2} s",
            harm.amount * rules.landed(way, Landing::FULL),
            harm.kind
        ));
    }
    let above = battle.harm(index, Way::Over).filter(|_| weapon.crushes);
    if let Some(harm) = above {
        // Shields are told more of what breaks them.
        let limit = |block| battle.crush_limit(weapon, harm.kind, block);
        out.push(format!(
            "  from above, crushes through a shield of 1 or 5 kg above {:.0} or {:.0}, \
             through a sword of 1.5 kg above {:.0}{}",
            limit(1.0),
            limit(5.0),
            limit(1.5),
            if weapon.breaks_shields {
                "; shields are told twice the damage"
            } else {
                ""
            }
        ));
    }
    if weapon.is_melee() {
        out.push(format!(
            "  the last blow was held for {:.2} s: x{:.2}",
            fighter.held_back,
            rules.held(fighter.held_back)
        ));
    }
    if weapon.couches
        && let Some(harm) = battle.couched_harm(index, 9.0)
    {
        out.push(format!(
            "  couched at 9 m/s: {:.0} {:?}",
            harm.amount, harm.kind
        ));
    }
    let missile = battle.missile_speed(index).zip(battle.missile_harm(index));
    if let Some((speed, (harm, strength))) = missile {
        let far = |meters: f32| {
            let left = (-rules.friction * meters).exp();
            harm.amount * rules.slowed(left, 1.0) + strength
        };
        let feed = fighter
            .held
            .and_then(|h| fighter.gear.ammunition[h].as_ref());
        let pierces = feed.is_some_and(|f| f.pierces);
        out.push(format!(
            "  missiles: {speed:.1} m/s, {:.0} {:?} at once, {:.0} after 50 m, {:.0} after 100 m{}{}",
            far(0.0),
            harm.kind,
            far(50.0),
            far(100.0),
            if pierces { ", may go through shields" } else { "" },
            if battle.rain { ", it rains" } else { "" },
        ));
    }
    if let Some(faces) = battle.horse_yaw(fighter) {
        out.extend(from_the_saddle(fighter, angle_between(faces, fighter.yaw)));
    }
    let arc = weapon.mounted_arc().filter(|_| fighter.is_rider());
    if let Some([left, right]) = arc.map(|arc| arc.map(f32::to_degrees)) {
        let horse = fighter.partner.map(|h| &battle.fighters[h]);
        let faces = horse.map_or(fighter.yaw, |h| h.yaw);
        let turned = angle_between(faces, fighter.yaw).to_degrees();
        out.push(format!(
            "  from the saddle shoots {left:.0} degrees to the left of the horse and {right:.0} \
             to the right; aims {:.0} to the {}{}",
            turned.abs(),
            if turned < 0.0 { "right" } else { "left" },
            if (-right..=left).contains(&turned) {
                ""
            } else {
                ": beyond, the missile goes along the limit"
            }
        ));
    }
    if let Some(shield) = &fighter.gear.shield {
        let place = match fighter.shield_on_back() {
            Some(_) => "on the back",
            None => "on the arm",
        };
        let [resistance, skill] = [shield.resistance, talent.shield];
        out.push(format!(
            "shield {place}: resistance {resistance:.0}, skill {skill:.0}"
        ));
    }
    let on_body = fight.hanging(index).into_iter();
    let on_body: Vec<String> = on_body
        .map(|(item, seen, shape)| {
            let item = usize::try_from(item).ok();
            let id = item.and_then(|i| module.items.get(i)).map(|i| &*i.id);
            let id = id.unwrap_or("?");
            if seen {
                format!("{id} (shape {shape})")
            } else {
                format!("{id} (unseen)")
            }
        })
        .collect();
    if !on_body.is_empty() {
        out.push(format!("on the body: {}", on_body.join(", ")));
    }
    let load = fighter.load();
    out.push(format!(
        "runs {:.2} m/s with {load:.1} kg, gains {:.1} m/s in a second{}",
        RUN * rules.swiftness(talent, load),
        rules.acceleration(talent, fighter.gear.weight),
        if rules.runs_faster {
            ", can_run_faster_with_skills"
        } else {
            ""
        }
    ));
    Ok(out.join("\n"))
}

fn props(app: &mut World, words: &[&str]) -> Answer {
    let from = eyes(app).map_or([0.0; 3], |e| from_bevy(e.translation));
    let world = &machine(app)?.host;
    let wanted = words.join(" ").to_lowercase();
    let mut found: Vec<(f32, String)> = (world.stage.props.iter().enumerate())
        .map(|(index, prop)| {
            let id = listing::called(&world.module, listing::PROP, prop.kind);
            let at = prop.position.origin;
            let far = Vec3::from(at).distance(from.into());
            let state = [
                (!prop.visible, ", hidden"),
                (prop.motion.is_some(), ", moves"),
                (prop.busy > 0.0, ", busy"),
            ];
            let mut state: String = state.iter().filter(|s| s.0).map(|s| s.1).collect();
            let kind = usize::try_from(prop.kind).ok();
            let kind = kind.and_then(|k| world.module.scene_props.get(k));
            if kind.is_some_and(warhorn_mission::props::usable) {
                state.push_str(", can be used");
            }
            if prop.broken {
                state.push_str(", destroyed");
            } else if prop.full > 0 {
                state.push_str(&format!(", {} of {} hp", prop.hit_points, prop.full));
            }
            let [x, y, z] = at;
            let text = format!("{index:>5} {far:>7.1} {id} at {x:.1} {y:.1} {z:.1}{state}");
            (far, text)
        })
        .filter(|(_, text)| text.to_lowercase().contains(&wanted))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    if found.is_empty() {
        return Err("there are no such props".to_owned());
    }
    let mut out = vec!["    #    away".to_owned()];
    out.extend(found.into_iter().map(|(_, text)| text));
    Ok(cut(out, 60))
}

fn ahead(app: &mut World, _: &[&str]) -> Answer {
    let eyes = eyes(app).ok_or("there is no camera in a scene")?;
    let line = (eyes.translation, eyes.forward());
    let found = app.run_system_cached_with(strike, line);
    let found = found.map_err(|_| "nothing is solid here")?;
    let Some(found) = found else {
        return Ok("nothing".to_owned());
    };
    let prop = found
        .known
        .prop
        .map_or_else(String::new, |p| format!(", prop {p}"));
    let (name, far) = (&found.known.name, found.distance);
    Ok(format!(
        "{name}{prop}, {far:.2} m away, at {}",
        place(found.place)
    ))
}

fn overlays(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let mouse = need::<SceneMouse>(app, "there is no battle here")?;
    let campaign = need::<Campaign>(app, "no campaign is in a scene")?;
    let cursor = app.iter_entities().find_map(|e| e.get::<CursorOptions>());
    let caught = cursor.is_some_and(|c| c.grab_mode != CursorGrabMode::None);
    let owner = if mouse.is_taken() {
        "the presentation"
    } else if mouse.is_busy() {
        "the fight, which waits for the buttons to be let go"
    } else if caught {
        "the fight"
    } else {
        "nobody: the cursor is free"
    };
    let mut lines = vec![format!("the mouse is with {owner}")];
    let Some(shown) = &campaign.0.host.ui.presentation else {
        lines.push("nothing is shown over the scene".to_owned());
        return Ok(lines.join("\n"));
    };
    let name = usize::try_from(shown.id).ok();
    let name = name.and_then(|id| module.presentations.get(id));
    lines.push(format!(
        "{}, {} overlays, {}",
        name.map_or("?", |p| p.id.as_str()),
        shown.overlays.len(),
        if shown.takes_mouse {
            "answered with the mouse"
        } else {
            "leaves the mouse alone"
        },
    ));
    if let Some([x, y]) = mouse.point {
        let under = mouse.hovered();
        let under = under.map_or_else(|| "nothing".to_owned(), |id| format!("overlay {id}"));
        lines.push(format!("at {x:.3} {y:.3} it is on {under}"));
    }
    let wanted = words.join(" ").to_lowercase();
    for (id, overlay) in shown.overlays.iter().enumerate() {
        let picture = |resource: i64| {
            let found = usize::try_from(resource).ok();
            let found = found.and_then(|at| module.mesh_resources.get(at));
            found.map_or("?", |m| m.mesh.as_str())
        };
        let what = match overlay.kind {
            Kind::Mesh(mesh) | Kind::ImageButton(mesh, _) | Kind::CheckBox(mesh, _) => {
                picture(mesh).to_owned()
            }
            Kind::List | Kind::Combo => overlay.items.join(" | "),
            _ => overlay.text.clone(),
        };
        let kind = match overlay.kind {
            Kind::Mesh(_) => "mesh",
            Kind::Tableau(_) => "tableau",
            Kind::ImageButton(..) => "image",
            Kind::CheckBox(..) => "check",
            Kind::Button => "button",
            Kind::Text | Kind::TextBox => "text",
            Kind::Slider => "slider",
            Kind::NumberBox => "number",
            Kind::Progress => "progress",
            Kind::Combo => "combo",
            Kind::List => "list",
        };
        let [x, y] = overlay.position;
        let [wide, high] = overlay.size;
        let color = overlay
            .color
            .map_or_else(|| "-".to_owned(), |c| format!("{:06x}", c & 0xff_ffff));
        let line = format!(
            "{id:>4} {kind:<7} at {x:.3} {y:.3} size {wide:.2} {high:.2} {color:>6} alpha {:>3} value {}{} {what}",
            overlay.alpha,
            overlay.value,
            if overlay.visible { "" } else { " hidden" },
        );
        if wanted.is_empty() || line.to_lowercase().contains(&wanted) {
            lines.push(line);
        }
    }
    Ok(cut(lines, 120))
}

fn click(app: &mut World, words: &[&str]) -> Answer {
    let overlay: usize = number(words.first().ok_or("which overlay?")?)?;
    let value = words.get(1).map(|w| number::<i64>(w)).transpose()?;
    let mut campaign = app
        .get_resource_mut::<Campaign>()
        .ok_or("no campaign is in a scene")?;
    let shown = campaign.0.host.ui.presentation.as_ref();
    let shown = shown.filter(|p| p.takes_mouse);
    let shown = shown.ok_or("nothing over the scene takes the mouse")?;
    let found = shown
        .overlays
        .get(overlay)
        .ok_or("there is no such overlay")?;
    // A check box changes to the other state.
    let value = value.unwrap_or_else(|| match found.kind {
        Kind::CheckBox(..) => i64::from(found.value == 0),
        _ => 0,
    });
    warhorn_world::overlays::change(&mut campaign.0, overlay, value);
    Ok(format!("overlay {overlay} was told {value}"))
}

fn outdoors(app: &mut World, _: &[&str]) -> Answer {
    let library = need::<Library>(app, "there is nothing to draw with here")?;
    let file = |texture: &str| {
        library
            .describe(texture)
            .unwrap_or_else(|| "cannot be read".into())
    };
    let mut lines = Vec::new();
    match &library.sky {
        None => lines.push("sky: this scene has none".to_owned()),
        Some(sky) => {
            let texture = sky.texture.as_deref();
            lines.push(format!(
                "sky: mesh {}, material {}, texture {}",
                sky.mesh,
                sky.material.as_deref().unwrap_or("missing"),
                texture.map_or_else(|| "missing".into(), |t| format!("{t} ({})", file(t))),
            ));
        }
    }
    match &library.ground {
        None => lines.push("ground: no outdoor scene has been loaded".to_owned()),
        Some(ground) => {
            lines.push("ground:".to_owned());
            for layer in &ground.layers {
                let what = match (layer.replaced, layer.changes.is_empty()) {
                    (true, _) => format!("replaced: {}", layer.changes.join(", ")),
                    (false, true) => "as it is".to_owned(),
                    (false, false) => layer.changes.join(", "),
                };
                lines.push(format!(
                    "  {:<12} {:<18} {:<24} {what}",
                    layer.ground, layer.texture, layer.source
                ));
            }
        }
    }
    Ok(lines.join("\n"))
}

fn particles(app: &mut World, _: &[&str]) -> Answer {
    let mut sources = std::collections::BTreeMap::<usize, usize>::new();
    for emitter in app.query::<&Emitter>().iter(app) {
        *sources.entry(emitter.system).or_default() += 1;
    }
    let particles = need::<Particles>(app, "there are no particles here")?;
    let lines = (0..particles.len()).filter_map(|system| {
        let alive = particles.alive(system);
        let from = sources.get(&system).copied().unwrap_or(0);
        let recipe = particles.recipe(system)?;
        let line = format!("{alive:>6} from {from:>3} sources: {}", recipe.id);
        (alive + from > 0).then_some(line)
    });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        return Ok("nothing is in the air".to_owned());
    }
    Ok(lines.join("\n"))
}

fn draw(app: &mut World, words: &[&str]) -> Answer {
    /// Seconds until the first lines can be seen, for a picture of them.
    const SETTLING: f32 = 0.5;
    app.resource_mut::<Console>().wait = SETTLING;
    let mut overlays = app.resource_mut::<Overlays>();
    for word in words {
        if *word == "off" {
            overlays.0.clear();
            continue;
        }
        let kind = KINDS.iter().find(|(name, _)| name == word);
        let (kind, _) = kind.ok_or_else(|| {
            let all: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
            format!("{word:?} cannot be drawn, only {} or off", all.join(", "))
        })?;
        if !overlays.0.remove(kind) {
            overlays.0.insert(kind);
        }
    }
    let lines = KINDS.iter().map(|(name, about)| {
        let mark = if overlays.0.contains(name) { '+' } else { ' ' };
        format!("{mark} {name:<8} {about}")
    });
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

fn toggle_place(app: &mut World, _: &[&str]) -> Answer {
    let mut overlays = app.resource_mut::<Overlays>();
    if overlays.0.remove("place") {
        return Ok("hidden".to_owned());
    }
    overlays.0.insert("place");
    whereabouts(app)
}

fn burst(app: &mut World, words: &[&str]) -> Answer {
    let name = words.first().ok_or("which particles?")?;
    let percent: f32 = words.get(1).map_or(Ok(100.0), |w| number(w))?;
    let eyes = eyes(app).ok_or("there is no camera in a scene")?;
    let mut particles = app
        .get_resource_mut::<Particles>()
        .ok_or("no particles here")?;
    let system = particles.find(name);
    let system = system.ok_or_else(|| format!("there are no particles {name:?}"))?;
    let at = eyes.translation + eyes.forward() * 5.0;
    particles.burst(system, Transform::from_translation(at), percent);
    Ok(format!("at {}", place(at)))
}

fn still(app: &mut World, _: &[&str]) -> Answer {
    let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
    fight.battle.still = !fight.battle.still;
    let is = fight.battle.still;
    Ok(if is { "all stand still" } else { "they go on" }.to_owned())
}

fn heal(app: &mut World, words: &[&str]) -> Answer {
    let index = who(need::<Fight>(app, NO_FIGHT)?, words.first())?;
    let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
    let fighter = &mut fight.battle.fighters[index];
    if !fighter.is_up() {
        return Err("it is too late".to_owned());
    }
    fighter.health = fighter.full;
    Ok(format!("#{index} has {:.0}", fighter.full))
}

fn director(app: &mut World, words: &[&str]) -> Answer {
    let off = words.first() == Some(&"off");
    let field = &mut machine_mut(app)?.host.stage.field;
    let now = field.seconds;
    if off {
        field.camera = Directed::default();
    }
    let camera = &field.camera;
    let place = camera.place(now);
    let [x, y, z] = place.origin;
    let [right, forward, up] = place.axes;
    let [red, green, blue, alpha] = camera.color(now);
    Ok(format!(
        "{} camera at {x:.2} {y:.2} {z:.2}, looks {:.0} degrees from north and {:.0} up, \
         right {:.2} {:.2} {:.2}, up {:.2} {:.2} {:.2}\n\
         color over the picture: {red:.2} {green:.2} {blue:.2}, covers {alpha:.2}",
        if camera.is_manual() {
            "the scripts' own"
        } else {
            "the usual"
        },
        (-forward[0]).atan2(forward[1]).to_degrees(),
        forward[2].clamp(-1.0, 1.0).asin().to_degrees(),
        right[0],
        right[1],
        right[2],
        up[0],
        up[1],
        up[2],
    ))
}

fn mount(app: &mut World, words: &[&str]) -> Answer {
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let index = who(fight, words.first())?;
    let battle = &fight.battle;
    let free = |horse: &usize| battle.can_ride(index, *horse);
    let far = |horse: usize| (battle.fighters[horse].feet - battle.fighters[index].feet).length();
    let horse = match words.get(1) {
        Some(word) => who(fight, Some(word))?,
        None => (0..battle.fighters.len())
            .filter(free)
            .min_by(|a, b| far(*a).total_cmp(&far(*b)))
            .ok_or_else(|| format!("there is no horse that #{index} could ride"))?,
    };
    if !free(&horse) {
        return Err(format!("#{index} cannot ride #{horse} now"));
    }
    let away = far(horse);
    let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
    if fight.battle.saddle(index, Saddle::On(horse)) {
        Ok(format!("#{index} gets on #{horse}"))
    } else {
        Err(format!(
            "#{horse} is {away:.1} m away, {MOUNT_REACH:.1} m or less is needed, and a horse that \
             stands"
        ))
    }
}

fn dismount(app: &mut World, words: &[&str]) -> Answer {
    let index = who(need::<Fight>(app, NO_FIGHT)?, words.first())?;
    let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
    if fight.battle.saddle(index, Saddle::Off) {
        Ok(format!("#{index} gets off"))
    } else {
        Err(format!("#{index} sits on no horse that stands"))
    }
}

/// The name of an item as it is read.
fn item_name(module: &Module, item: i64) -> String {
    let item = usize::try_from(item).ok();
    let item = item.and_then(|i| module.items.get(i));
    item.map_or_else(|| "nothing".to_owned(), |i| i.name.replace('_', " "))
}

fn things(app: &mut World, _: &[&str]) -> Answer {
    let module = need_module(app)?;
    let feet = app
        .get_resource::<Fight>()
        .and_then(|f| Some(f.battle.fighters.get(f.player?)?.feet));
    let stage = &machine(app)?.host.stage;
    let mut lines = Vec::new();
    for (number, prop, thing) in stage.things() {
        let away = feet.map(|feet| to_bevy_vec(prop.position.origin).distance(feet));
        let away = away.map_or_else(String::new, |d| format!(", {d:.1} m away"));
        let left = thing
            .left
            .map_or_else(String::new, |n| format!(" ({n} left)"));
        let name = item_name(&module, thing.item);
        let lay = format!("{:?}", thing.lay).to_lowercase();
        lines.push(format!("thing {number}: {name}{left}, {lay}{away}"));
    }
    if lines.is_empty() {
        lines.push("nothing lies in the scene".to_owned());
    }
    Ok(lines.join("\n"))
}

fn drop_held(app: &mut World, words: &[&str]) -> Answer {
    let index = who(need::<Fight>(app, NO_FIGHT)?, words.first())?;
    let module = need_module(app)?;
    app.try_resource_scope::<Campaign, _>(|app, mut campaign| {
        let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
        if fight.drop_held(&mut campaign, &module, index) {
            Ok(format!("#{index} lets go"))
        } else {
            Err(format!("#{index} holds nothing that can be dropped"))
        }
    })
    .ok_or("no scene is open")?
}

fn pickup(app: &mut World, words: &[&str]) -> Answer {
    let index = who(need::<Fight>(app, NO_FIGHT)?, words.first())?;
    let wanted = words.get(1).map(|w| number(w)).transpose()?;
    let module = need_module(app)?;
    app.try_resource_scope::<Campaign, _>(|app, mut campaign| {
        let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
        let thing = wanted
            .or_else(|| fight.thing_in_reach(&campaign, &module, index))
            .ok_or_else(|| format!("nothing lies within {REACH:.1} m of #{index}"))?;
        let item = campaign.0.host.stage.props.get(thing).and_then(|p| p.thing);
        let item = item
            .ok_or_else(|| format!("there is no thing {thing}"))?
            .item;
        if fight.take_up(&mut campaign, &module, index, thing) {
            Ok(format!(
                "#{index} takes up the {}",
                item_name(&module, item)
            ))
        } else {
            Err(format!(
                "#{index} cannot take up the {}",
                item_name(&module, item)
            ))
        }
    })
    .ok_or("no scene is open")?
}

fn kick(app: &mut World, words: &[&str]) -> Answer {
    let index = who(need::<Fight>(app, NO_FIGHT)?, words.first())?;
    let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
    if fight.battle.fighters[index].start_kick() {
        Ok(format!("#{index} kicks"))
    } else {
        Err(format!("#{index} cannot kick now"))
    }
}

fn mode(app: &mut World, words: &[&str]) -> Answer {
    let index = who(need::<Fight>(app, NO_FIGHT)?, words.first())?;
    let mut fight = app.get_resource_mut::<Fight>().ok_or(NO_FIGHT)?;
    let fighter = &mut fight.battle.fighters[index];
    if fighter.turn_weapon() {
        let item = fighter.weapon().item;
        let module = need_module(app)?;
        Ok(format!(
            "#{index} now holds the {}",
            item_name(&module, item)
        ))
    } else {
        Err(format!("the weapon of #{index} has no other form now"))
    }
}

fn face(app: &mut World, words: &[&str]) -> Answer {
    let numbers: Vec<f32> = words.iter().filter_map(|w| w.parse().ok()).collect();
    let [x, y, z] = numbers[..] else {
        return Err("towards which x, y and z?".to_owned());
    };
    let eyes = eyes(app).ok_or("there is no camera in a scene")?;
    let way = to_bevy_vec([x, y, z]) - eyes.translation;
    let mut look = app.get_resource_mut::<Look>().ok_or("no scene is open")?;
    look.yaw = (-way.x).atan2(-way.z);
    Ok("done".to_owned())
}

fn strike_prop(app: &mut World, words: &[&str]) -> Answer {
    let index: usize = (words.first().and_then(|w| w.parse().ok())).ok_or("which prop?")?;
    let damage = match words.get(1) {
        Some(word) => word.parse().map_err(|_| "how much damage?")?,
        None => 100,
    };
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let player = fight.player.ok_or("there is no player")?;
    let feet = fight.battle.fighters[player].feet;
    let mut campaign = (app.get_resource_mut::<Campaign>()).ok_or("no scene is open")?;
    if campaign.0.host.stage.props.get(index).is_none() {
        return Err(format!("there is no prop {index}"));
    }
    props::strike(&mut campaign, index, damage, player as i64, feet);
    let prop = &campaign.0.host.stage.props[index];
    Ok(if prop.broken {
        "destroyed".to_owned()
    } else if prop.full == 0 {
        "struck; it has no hit points".to_owned()
    } else {
        format!("{} of {} hit points are left", prop.hit_points, prop.full)
    })
}

fn kill(app: &mut World, words: &[&str]) -> Answer {
    /// More than anyone has.
    const MORTAL: i64 = 100_000;
    let fight = need::<Fight>(app, NO_FIGHT)?;
    let fighters = &fight.battle.fighters;
    let victims: Vec<usize> = match words.first() {
        Some(&"enemies") => {
            let player = fight.player.ok_or("whose enemies?")?;
            let team = fighters[player].team;
            let all = (0..fighters.len()).filter(|&i| {
                let other = &fighters[i];
                !other.is_horse() && other.is_up() && fight.battle.are_enemies(team, other.team)
            });
            all.collect()
        }
        Some(word) => vec![who(fight, Some(word))?],
        None => return Err("whom?".to_owned()),
    };
    // Whoever is struck without an enemy strikes themselves.
    let killer = fight.player;
    let blows = victims.iter().map(|&victim| Blow {
        victim: victim as i64,
        attacker: killer.unwrap_or(victim) as i64,
        damage: Some(MORTAL),
        item: -1,
    });
    let blows: Vec<Blow> = blows.collect();
    let count = blows.len();
    machine_mut(app)?.host.stage.field.blows.extend(blows);
    Ok(format!("{count} struck down"))
}

fn teleport(app: &mut World, words: &[&str]) -> Answer {
    let player = need::<Fight>(app, NO_FIGHT)?.player;
    let player = player.ok_or("the player is not here")?;
    let yaw = need::<Fight>(app, NO_FIGHT)?.battle.fighters[player].yaw;
    let stage = &mut machine_mut(app)?.host.stage;
    let position = match words {
        ["entry", number] => {
            let number: i64 = super::number(number)?;
            let entry = stage.field.entries.get(&number).copied();
            entry.ok_or_else(|| format!("there is no entry point {number}"))?
        }
        [x, y, z] => {
            let to = [number(x)?, number(y)?, number(z)?];
            standing(to_bevy_vec(to), yaw)
        }
        _ => return Err("to `x y z` or to `entry <number>`".to_owned()),
    };
    // The horse goes where its rider goes.
    let agent = stage
        .agents
        .get_mut(player)
        .ok_or("the player is not here")?;
    agent.position = position;
    let [x, y, z] = position.origin;
    Ok(format!("to {x:.1} {y:.1} {z:.1}"))
}
