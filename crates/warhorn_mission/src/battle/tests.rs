use super::gear::{Ammunition, Proficiency, Shield, Shot};
use super::rules::Harm;
use super::*;
use warhorn_world::agents::riding;

const TICK: f32 = 1.0 / 60.0;

fn sword() -> Weapon {
    let mut weapon = Weapon::fists();
    weapon.item = 1;
    weapon.thrust = Harm::new(256 + 22);
    weapon.swing = Harm::new(28);
    weapon.reach = 0.95;
    weapon.weight = 1.5;
    weapon.with_capabilities(0x180_000f)
}

fn lance() -> Weapon {
    let mut weapon = Weapon::fists();
    weapon.item = 2;
    weapon.proficiency = Proficiency::Polearm;
    weapon.thrust = Harm::new(256 + 26);
    weapon.swing = Harm::new(512 + 16);
    weapon.reach = 1.8;
    (weapon.couches, weapon.on_horseback) = (true, true);
    weapon.with_capabilities(0xc00_0300)
}

fn bow() -> Weapon {
    let mut weapon = Weapon::fists();
    weapon.item = 3;
    weapon.proficiency = Proficiency::Archery;
    weapon.both_hands = true;
    weapon.shooting = Style::Bow;
    weapon.shot = Some(Shot {
        rating: 55.0,
        needs: 0.0,
        harm: Harm::new(256 + 20).unwrap(),
        reloads: false,
        thrown: false,
    });
    weapon
}

fn shield() -> Shield {
    Shield {
        item: 4,
        hit_points: 200.0,
        full: 200.0,
        resistance: 2.0,
        size: 0.5,
        weight: 3.0,
        asks: false,
    }
}

fn steed() -> Steed {
    Steed {
        item: 5,
        armor: 10.0,
        hit_points: 120.0,
        top: 10.0,
        turning: 1.7,
        charge: 20.0,
        difficulty: 0.0,
    }
}

fn arrows() -> Ammunition {
    Ammunition {
        item: 6,
        harm: 1.0,
        left: 30,
        full: 30,
        pierces: false,
        kind: crate::outfit::ARROWS,
        used_up: false,
        weight: 0.0,
    }
}

fn armed(weapons: Vec<Weapon>, team: i64, at: Vec3, yaw: f32) -> Fighter {
    let gear = Gear {
        ammunition: (weapons.iter()).map(|w| w.shot.map(|_| arrows())).collect(),
        weapons,
        shield: None,
        spare: Vec::new(),
        armor: [15.0; 3],
        weight: 8.0,
        loose: Vec::new(),
    };
    Fighter::new(Talent::default(), gear, team, at, yaw)
}

fn battle() -> Battle {
    Battle::new(Rules::default(), Moves::simple(), 7)
}

fn run(battle: &mut Battle, seconds: f32) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..(seconds / TICK).round() as usize {
        battle.tick(TICK, &Plain);
        battle.drift(TICK);
        events.append(&mut battle.events);
    }
    events
}

/// Two fighters without a mind, who look at each other.
fn duel(distance: f32) -> Battle {
    let mut battle = battle();
    let far = Vec3::NEG_Z * distance;
    for (team, at, yaw) in [(0, Vec3::ZERO, 0.0), (1, far, std::f32::consts::PI)] {
        let mut fighter = armed(vec![sword()], team, at, yaw);
        fighter.mind = None;
        battle.join(fighter, None);
    }
    battle
}

fn blow(battle: &mut Battle, way: Way) -> Vec<Event> {
    battle.fighters[0].wish.attack = Some(way);
    let mut events = run(battle, 0.5);
    battle.fighters[0].wish.attack = None;
    events.extend(run(battle, 0.8));
    events
}

fn hits(events: &[Event]) -> Vec<(usize, f32)> {
    (events.iter())
        .filter_map(|e| match e {
            Event::Hit { victim, damage, .. } => Some((*victim, *damage)),
            _ => None,
        })
        .collect()
}

#[test]
fn every_blow_reaches_someone_who_stands_close() {
    for way in Way::ALL {
        let mut battle = duel(1.4);
        let events = blow(&mut battle, way);
        let hits = hits(&events);
        assert_eq!(hits.len(), 1, "{way:?}: {events:?}");
        assert_eq!(hits[0].0, 1);
        assert!((3.0..40.0).contains(&hits[0].1), "{way:?}: {hits:?}");
        assert!(battle.fighters[1].health < battle.fighters[1].full);
    }
    let mut battle = duel(3.5);
    assert_eq!(blow(&mut battle, Way::Right), []);
}

#[test]
fn a_blow_waits_until_it_is_let_go() {
    let mut battle = duel(1.4);
    battle.fighters[0].wish.attack = Some(Way::Over);
    assert_eq!(run(&mut battle, 3.0), []);
    assert_eq!(battle.fighters[0].act, Act::Ready(Way::Over));
    // Guarding takes it back.
    battle.fighters[0].wish.guard = Some(Way::Thrust);
    run(&mut battle, 0.1);
    assert_eq!(battle.fighters[0].act, Act::Guard(Way::Thrust));
}

#[test]
fn scripts_raise_and_lower_guards() {
    let mut battle = duel(9.0);
    let guard = |left| {
        Some(Forced::Guard {
            way: Way::Over,
            left,
        })
    };
    battle.fighters[0].forced = guard(1.0);
    run(&mut battle, 0.9);
    assert_eq!(battle.fighters[0].act, Act::Guard(Way::Over));
    // The time is over, and the fighter decides again.
    run(&mut battle, 0.2);
    assert_eq!(battle.fighters[0].forced, None);
    battle.fighters[0].wish.guard = None;
    run(&mut battle, 0.1);
    assert_eq!(battle.fighters[0].act, Act::Free);

    battle.fighters[0].forced = guard(10.0);
    run(&mut battle, 0.5);
    battle.fighters[0].relax();
    battle.fighters[0].wish.guard = None;
    run(&mut battle, 0.1);
    assert_eq!(battle.fighters[0].act, Act::Free);
}

#[test]
fn scripts_strike_and_hold_blows_back() {
    let strike = |holds| {
        Some(Forced::Strike {
            way: Way::Left,
            holds,
            left: 2.0,
        })
    };
    let mut battle = duel(1.4);
    battle.fighters[0].forced = strike(false);
    assert_eq!(hits(&run(&mut battle, 3.0)).len(), 1);
    assert_eq!(battle.fighters[0].forced, None);

    let mut battle = duel(1.4);
    battle.fighters[0].forced = strike(true);
    assert_eq!(run(&mut battle, 5.0), []);
    assert_eq!(battle.fighters[0].act, Act::Ready(Way::Left));
    battle.fighters[0].relax();
    battle.fighters[0].wish.attack = None;
    assert_eq!(run(&mut battle, 2.0), []);
    assert_eq!(battle.fighters[0].act, Act::Free);
}

#[test]
fn scripts_change_how_fast_someone_is() {
    let gone = |mounted: bool, haste: f32| {
        let mut battle = battle();
        let mut fighter = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
        fighter.mind = None;
        (fighter.haste, fighter.horse_haste) = (haste, haste);
        fighter.wish.velocity = Vec3::NEG_Z * 4.0;
        fighter.wish.ride = 8.0;
        battle.join(fighter, mounted.then(steed));
        run(&mut battle, 4.0);
        battle.fighters[0].feet.length()
    };
    for mounted in [false, true] {
        let [all, half, none] = [1.0, 0.5, 0.0].map(|haste| gone(mounted, haste));
        assert!(all > 4.0, "{mounted}: {all}");
        assert!(
            (0.3..0.7).contains(&(half / all)),
            "{mounted}: {half} {all}"
        );
        assert!(none < 0.5, "{mounted}: {none}");
    }
}

#[test]
fn a_blow_that_has_just_begun_may_still_come_from_elsewhere() {
    let mut battle = duel(1.4);
    battle.fighters[0].wish.attack = Some(Way::Right);
    run(&mut battle, REDIRECT / 2.0);
    battle.fighters[0].wish.attack = Some(Way::Over);
    run(&mut battle, REDIRECT);
    assert_eq!(battle.fighters[0].act, Act::Ready(Way::Over));
    battle.fighters[0].wish.attack = Some(Way::Thrust);
    run(&mut battle, 0.1);
    assert_eq!(battle.fighters[0].act, Act::Ready(Way::Over));
}

#[test]
fn only_the_right_guard_stops_a_blow() {
    for way in Way::ALL {
        for guard in Way::ALL {
            let mut battle = duel(1.4);
            battle.fighters[1].wish.guard = Some(guard);
            run(&mut battle, 0.2);
            let events = blow(&mut battle, way);
            let stopped = (events.iter()).any(|e| matches!(e, Event::Blocked { .. }));
            assert_eq!(stopped, guard == way.answer(), "{way:?} {guard:?}");
            assert_eq!(hits(&events).is_empty(), stopped);
        }
    }
}

#[test]
fn shields_stop_blows_from_the_front_until_they_break() {
    let mut battle = duel(1.4);
    battle.fighters[1].gear.shield = Some(shield());
    battle.fighters[1].wish.guard = Some(Way::Over);
    run(&mut battle, 0.2);
    let mut broken = false;
    for _ in 0..40 {
        let events = blow(&mut battle, Way::Right);
        if broken {
            break;
        }
        assert!(hits(&events).is_empty());
        broken = events.contains(&Event::ShieldBroken(1));
    }
    assert!(broken);

    let mut battle = duel(1.4);
    battle.fighters[1].gear.shield = Some(shield());
    battle.fighters[1].wish.guard = Some(Way::Over);
    // Looks away.
    (battle.fighters[1].yaw, battle.fighters[1].wish.yaw) = (0.0, 0.0);
    run(&mut battle, 0.2);
    assert_eq!(hits(&blow(&mut battle, Way::Right)).len(), 1);
}

#[test]
fn a_hit_interrupts_and_enough_of_them_kill() {
    let mut battle = duel(1.4);
    battle.fighters[1].wish.attack = Some(Way::Over);
    run(&mut battle, 0.1);
    let mut downs = 0;
    for _ in 0..20 {
        for event in blow(&mut battle, Way::Over) {
            match event {
                Event::Down { victim, killer, .. } => {
                    assert_eq!((victim, killer), (1, Some(0)));
                    downs += 1;
                }
                Event::Hit { attacker, .. } => assert_eq!(attacker, 0),
                _ => {}
            }
        }
    }
    assert_eq!(downs, 1);
    assert!(!battle.fighters[1].is_up());
    assert_eq!(battle.fighters[0].kills, 1);
}

#[test]
fn arrows_fly_and_shields_catch_them() {
    let shot = |shield_up: bool| {
        let mut battle = battle();
        let mut archer = armed(vec![bow()], 0, Vec3::ZERO, 0.0);
        archer.talent.proficiencies = [350.0; 7];
        archer.mind = None;
        let far = Vec3::NEG_Z * 30.0;
        archer.wish.pitch = shots::elevation(30.0, -0.25, 66.0, 0.002);
        battle.join(archer, None);
        let mut victim = armed(vec![sword()], 1, far, std::f32::consts::PI);
        victim.mind = None;
        if shield_up {
            victim.gear.shield = Some(shield());
            victim.wish.guard = Some(Way::Over);
        }
        battle.join(victim, None);
        battle.fighters[0].wish.attack = Some(Way::Over);
        let mut events = run(&mut battle, 1.6);
        battle.fighters[0].wish.attack = None;
        events.extend(run(&mut battle, 1.5));
        assert!(events.contains(&Event::Shot(0)));
        assert!(battle.missiles.is_empty());
        let feed = battle.fighters[0].gear.ammunition[0].as_ref().unwrap();
        assert_eq!(feed.left, 29);
        (hits(&events).len(), battle.fighters[1].health)
    };
    let (count, health) = shot(false);
    assert_eq!(count, 1);
    assert!(health < 40.0, "{health}");
    assert_eq!(shot(true).0, 0);
}

#[test]
fn a_couched_lance_kills_at_a_gallop() {
    let mut battle = battle();
    let mut rider = armed(vec![lance()], 0, Vec3::ZERO, 0.0);
    rider.mind = None;
    rider.wish.ride = 10.0;
    battle.join(rider, Some(steed()));
    let mut victim = armed(vec![sword()], 1, Vec3::new(0.2, 0.0, -30.0), 3.1);
    victim.mind = None;
    battle.join(victim, None);
    battle.fighters[0].wish.pitch = -0.1;
    let events = run(&mut battle, 5.0);
    let hits = hits(&events);
    assert!(hits.iter().any(|(_, damage)| *damage > 30.0), "{events:?}");
    assert!(!battle.fighters[2].is_up());
}

#[test]
fn a_rider_falls_with_the_horse() {
    let mut battle = battle();
    let rider = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    battle.join(rider, Some(steed()));
    assert_eq!(battle.fighters[1].partner, Some(0));
    battle.hurt(1, None, 500.0, false);
    assert!(!battle.fighters[1].is_up());
    let rider = &battle.fighters[0];
    assert!(rider.is_up() && !rider.is_rider());
    assert_eq!(rider.act, Act::Fallen { from_horse: true });
    run(&mut battle, 2.0);
    assert_eq!(battle.fighters[0].act, Act::Free);
}

#[test]
fn a_riderless_horse_runs_from_people_where_the_module_says() {
    let ridden_down = |flee: bool| {
        let mut rules = Rules::default();
        rules.horses_flee = flee;
        let mut battle = Battle::new(rules, Moves::simple(), 7);
        battle.join(armed(vec![sword()], 0, Vec3::ZERO, 0.0), Some(steed()));
        assert!(!battle.fighters[1].lost_rider);
        battle.hurt(0, None, 500.0, false);
        battle
    };
    let still = ridden_down(false);
    assert!(still.fighters[1].lost_rider);
    assert_eq!(still.drive(1).unwrap().velocity, Vec3::ZERO);
    // Nobody is left to run from.
    let mut battle = ridden_down(true);
    assert_eq!(battle.drive(1).unwrap().velocity, Vec3::ZERO);
    let behind = Vec3::Z * 5.0;
    battle.join(armed(vec![sword()], 1, behind, 0.0), None);
    let drive = battle.drive(1).unwrap();
    assert!(drive.velocity.length() > 0.0);
    // The person is behind the horse, so it goes on ahead.
    assert!(drive.yaw.abs() < 0.01, "{}", drive.yaw);
    // A horse that was left standing without a fight does not run.
    battle.fighters[1].lost_rider = false;
    assert_eq!(battle.drive(1).unwrap().velocity, Vec3::ZERO);
}

#[test]
fn a_module_may_forbid_blows_in_the_air() {
    let strikes = |forbidden: bool, airborne: bool| {
        let mut rules = Rules::default();
        rules.no_jump_attacks = forbidden;
        let mut battle = Battle::new(rules, Moves::simple(), 7);
        let mut fighter = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
        fighter.mind = None;
        fighter.airborne = airborne;
        fighter.wish.attack = Some(Way::Right);
        battle.join(fighter, None);
        run(&mut battle, TICK);
        matches!(battle.fighters[0].act, Act::Ready(_))
    };
    assert!(strikes(false, true));
    assert!(strikes(true, false));
    assert!(!strikes(true, true));
}

#[test]
fn whoever_loses_the_horse_keeps_the_group() {
    use warhorn_world::agents::class;
    let mut battle = battle();
    let mut rider = armed(vec![lance(), sword()], 0, Vec3::ZERO, 0.0);
    // As horse archers have it.
    (rider.division, rider.on_foot) = (class::CAVALRY, class::ARCHERS);
    battle.join(rider, Some(steed()));
    assert_eq!(battle.fighters[0].class(), class::CAVALRY);
    battle.fighters[0].partner = None;
    assert_eq!(battle.fighters[0].class(), class::ARCHERS);
    assert_eq!(battle.fighters[0].division, class::CAVALRY);
}

fn army(battle: &mut Battle, team: i64, kinds: &[usize]) {
    let side = if team == 0 { 1.0 } else { -1.0 };
    let yaw = if team == 0 { 0.0 } else { std::f32::consts::PI };
    for (row, count) in kinds.iter().enumerate() {
        for n in 0..*count {
            let x = (n as f32 - *count as f32 / 2.0) * 1.6;
            let at = Vec3::new(x, 0.0, side * (20.0 + row as f32 * 3.0));
            let mut fighter = match row {
                0 => armed(vec![sword()], team, at, yaw),
                1 => armed(vec![bow(), sword()], team, at, yaw),
                _ => armed(vec![lance(), sword()], team, at, yaw),
            };
            if row == 0 {
                fighter.gear.shield = Some(shield());
            }
            fighter.talent.proficiencies = [120.0; 7];
            battle.join(fighter, (row == 2).then(steed));
        }
    }
}

#[test]
fn armies_fight_until_one_is_gone() {
    let mut battle = battle();
    army(&mut battle, 0, &[8, 6, 4]);
    army(&mut battle, 1, &[8, 6, 4]);
    let mut seconds = 0.0;
    while battle.standing(0) > 0 && battle.standing(1) > 0 {
        run(&mut battle, 1.0);
        seconds += 1.0;
        let left = (battle.standing(0), battle.standing(1));
        assert!(seconds < 300.0, "{left:?} after {seconds} seconds");
    }
    assert!(seconds > 10.0, "{seconds}");
    let kills: u32 = battle.fighters.iter().map(|f| f.kills).sum();
    assert!(kills >= 18, "{kills}");
}

#[test]
fn the_same_seed_gives_the_same_battle() {
    let fight = || {
        let mut battle = battle();
        army(&mut battle, 0, &[5, 3, 2]);
        army(&mut battle, 1, &[5, 3, 2]);
        run(&mut battle, 20.0);
        (battle.fighters.iter())
            .map(|f| (f.feet.to_array().map(f32::to_bits), f.health.to_bits()))
            .collect::<Vec<_>>()
    };
    assert_eq!(fight(), fight());
}

#[test]
fn those_who_flee_leave() {
    let mut battle = battle();
    army(&mut battle, 0, &[3]);
    for fighter in &mut battle.fighters {
        fighter.fleeing = true;
    }
    run(&mut battle, 40.0);
    assert_eq!(battle.standing(0), 0);
    assert!((battle.fighters.iter()).all(|f| f.fate == Fate::Routed));
}

/// Equal armies must win equally often, wherever they stand in the list.
#[test]
fn neither_side_has_an_advantage() {
    let mut wins = [0; 2];
    let mut left = [0; 2];
    for seed in 0..40 {
        let mut battle = Battle::new(Rules::default(), Moves::simple(), seed + 1);
        for (team, z, yaw) in [(0, 15.0, 0.0), (1, -15.0, std::f32::consts::PI)] {
            for n in 0..20 {
                let at = Vec3::new(n as f32 * 1.5 - 15.0, 0.0, z);
                let mut fighter = armed(vec![sword()], team, at, yaw);
                fighter.gear.shield = (n % 2 == 0).then(shield);
                battle.join(fighter, None);
            }
        }
        for _ in 0..200 {
            run(&mut battle, 0.5);
            if battle.standing(0) == 0 || battle.standing(1) == 0 {
                break;
            }
        }
        let standing = [battle.standing(0), battle.standing(1)];
        wins[usize::from(standing[1] > standing[0])] += 1;
        (left[0], left[1]) = (left[0] + standing[0], left[1] + standing[1]);
    }
    assert!(wins.iter().all(|w| *w >= 10), "{wins:?} {left:?}");
}

/// Riders who charge each other must win as often from either end of the field,
/// however the numbers of their headings are rounded.
#[test]
fn neither_end_of_the_field_favors_riders() {
    let mut wins = [0; 2];
    for seed in 0..100 {
        let mut battle = Battle::new(Rules::default(), Moves::simple(), seed + 1);
        for (team, z, yaw) in [(0, 50.0, 0.0), (1, -50.0, std::f32::consts::PI)] {
            let mut fighter = armed(vec![sword()], team, Vec3::new(0.0, 0.0, z), yaw);
            fighter.talent.proficiencies = [120.0; 7];
            battle.join(fighter, Some(steed()));
        }
        for _ in 0..600 {
            run(&mut battle, 0.5);
            if battle.standing(0) == 0 || battle.standing(1) == 0 {
                break;
            }
        }
        wins[usize::from(battle.standing(1) > battle.standing(0))] += 1;
    }
    assert!(wins.iter().all(|w| *w >= 35), "{wins:?}");
}

/// A blow that was stopped before it began must not be waited for.
#[test]
fn duels_come_to_an_end() {
    for seed in 0..20 {
        let mut battle = Battle::new(Rules::default(), Moves::simple(), seed);
        for (team, z, yaw) in [(0, 0.0, 0.0), (1, -6.0, std::f32::consts::PI)] {
            let at = Vec3::new(0.0, 0.0, z);
            battle.join(armed(vec![sword()], team, at, yaw), None);
        }
        run(&mut battle, 120.0);
        let up = battle.fighters.iter().filter(|f| f.is_up()).count();
        assert!(up < 2, "the duel with seed {seed} goes on");
    }
}

/// The minds of many are made up on several processors at once.
#[test]
fn great_battles_repeat_themselves() {
    let fought = || {
        let mut battle = battle();
        for number in 0..200 {
            let team = number % 2;
            let at = Vec3::new((number / 2) as f32 * 0.8, 0.0, team as f32 * 12.0);
            let yaw = team as f32 * std::f32::consts::PI;
            let weapon = if number % 6 < 2 { bow() } else { sword() };
            battle.join(armed(vec![weapon], team, at, yaw), None);
        }
        run(&mut battle, 12.0);
        let state = |f: &Fighter| (f.feet.to_array().map(f32::to_bits), f.is_up());
        battle.fighters.iter().map(state).collect::<Vec<_>>()
    };
    let first = fought();
    assert!(first.iter().filter(|(_, up)| !up).count() > 10);
    assert!(first == fought());
}

/// Two that stand in the same place come apart, and nobody else moves.
#[test]
fn bodies_push_each_other_apart() {
    let mut battle = battle();
    for x in [0.0, 0.0, 5.0] {
        let mut fighter = armed(vec![sword()], 0, Vec3::X * x, 0.0);
        fighter.mind = None;
        battle.join(fighter, None);
    }
    battle.tick(TICK, &Plain);
    let push = |i: usize| battle.fighters[i].push;
    assert!(push(0).length() > 0.5, "{}", push(0));
    assert_eq!(push(0), -push(1));
    assert_eq!(push(2), Vec3::ZERO);
}

/// Archers do not shoot their own side in the back, however far away. They
/// step aside until nobody is in the way.
#[test]
fn archers_wait_for_a_free_shot() {
    let shoot = |friend: Option<f32>, seconds: f32| {
        let mut battle = battle();
        battle.join(armed(vec![bow()], 0, Vec3::ZERO, 0.0), None);
        for (team, away) in [(1, Some(50.0)), (0, friend)] {
            let Some(away) = away else { continue };
            let mut fighter = armed(vec![sword()], team, Vec3::NEG_Z * away, 0.0);
            fighter.mind = None;
            battle.join(fighter, None);
        }
        run(&mut battle, seconds);
        let volleys = battle.volleys.get(&0).copied().unwrap_or_default();
        (volleys, battle.fighters[0].feet.x.abs())
    };
    // Nobody is in danger who stands behind the enemy.
    for friend in [None, Some(53.0)] {
        let (volleys, aside) = shoot(friend, 8.0);
        assert!(volleys.shot > 0 && aside < 0.1, "{friend:?}: {volleys:?}");
    }
    for friend in [46.0, 5.0] {
        let (volleys, aside) = shoot(Some(friend), 12.0);
        assert!(volleys.shot > 0 && aside > 0.3, "{friend}: {volleys:?}");
        assert_eq!(volleys.friends, 0, "{friend}: {volleys:?}");
    }
}

/// Whoever loses sight of the enemy does not let the arrow go.
#[test]
fn a_bow_is_lowered_when_the_enemy_is_gone() {
    let mut battle = battle();
    battle.join(armed(vec![bow()], 0, Vec3::ZERO, 0.0), None);
    let mut enemy = armed(vec![sword()], 1, Vec3::NEG_Z * 50.0, 0.0);
    enemy.mind = None;
    battle.join(enemy, None);
    while !matches!(battle.fighters[0].act, Act::Ready(_)) {
        run(&mut battle, TICK);
        assert!(battle.seconds < 5.0);
    }
    battle.hurt(1, None, 1000.0, false);
    run(&mut battle, 6.0);
    assert_eq!(battle.volleys.get(&0), None);
    assert_eq!(battle.fighters[0].act, Act::Free);
}

#[test]
fn axes_ruin_shields_twice_as_fast() {
    let lost = |breaks: bool| {
        let mut battle = duel(1.4);
        battle.fighters[0].gear.weapons[0].breaks_shields = breaks;
        let victim = &mut battle.fighters[1];
        victim.gear.shield = Some(Shield {
            resistance: 0.0,
            ..shield()
        });
        victim.wish.guard = Some(Way::Over);
        run(&mut battle, 0.3);
        blow(&mut battle, Way::Over);
        let shield = battle.fighters[1].gear.shield.as_ref().unwrap();
        shield.full - shield.hit_points
    };
    let (sword, axe) = (lost(false), lost(true));
    assert!(sword > 10.0, "{sword}");
    // Fractions of a hit point are not lost.
    assert!((axe - 2.0 * sword).abs() <= 1.0, "{sword} {axe}");
}

/// As soldiers of the original.
#[test]
fn riders_shoot_only_if_they_have_learned_it() {
    let shots = |horse_archery: f32, shooting: Style| {
        let mut battle = battle();
        let mut rider = bow();
        rider.on_horseback = true;
        rider.shooting = shooting;
        let mut rider = armed(vec![rider, sword()], 0, Vec3::ZERO, 0.0);
        rider.talent.horse_archery = horse_archery;
        battle.join(rider, Some(steed()));
        let mut target = armed(vec![sword()], 1, Vec3::NEG_Z * 40.0, 0.0);
        (target.mind, target.health) = (None, 1e6);
        battle.join(target, None);
        let events = run(&mut battle, 20.0);
        (events.iter())
            .filter(|e| matches!(e, Event::Shot(0)))
            .count()
    };
    assert!(shots(0.0, Style::Bow) > 0);
    assert_eq!(shots(1.0, Style::Bow), 0);
    for other in [Style::Javelin, Style::Crossbow] {
        assert_eq!(shots(0.0, other), 0);
        assert_eq!(shots(1.0, other), 0);
        assert!(shots(2.0, other) > 0);
    }
}

#[test]
fn a_swing_goes_on_through_a_second_victim() {
    let struck = |way: Way| {
        let mut battle = duel(1.0);
        // Both are easy to reach, but the swing meets them one after another.
        let mut other = armed(vec![sword()], 1, Vec3::new(0.55, 0.0, -0.95), 0.0);
        other.mind = None;
        battle.join(other, None);
        let events = blow(&mut battle, way);
        let raw = events.iter().filter_map(|e| match e {
            Event::Hit { raw, .. } => Some(*raw),
            _ => None,
        });
        raw.collect::<Vec<f32>>()
    };
    let hits = struck(Way::Right);
    assert_eq!(hits.len(), 2, "{hits:?}");
    // Two points are those of the strength.
    let ratio = (hits[1] - 2.0) / (hits[0] - 2.0);
    assert!((ratio - 0.5).abs() < 0.01, "{hits:?}");
    // Two people who only stand close: nobody tried these.
    assert_eq!(struck(Way::Over).len(), 1);
    assert_eq!(struck(Way::Thrust).len(), 1);
}

#[test]
fn a_rider_gets_half_of_a_blow_that_hits_the_horse_too() {
    for way in Way::ALL {
        // A chop reaches a rider alone, unless the horse's head is in the way.
        let (far, yaw) = match way {
            Way::Over => (1.5, std::f32::consts::PI),
            _ => (1.3, 0.0),
        };
        // What the rider gets of the weapon, if the second victim gets so much.
        let struck = |second: f32| {
            let mut battle = duel(1.0);
            battle.rules.tuning.second = second;
            let rider = battle.join(
                armed(vec![sword()], 1, Vec3::new(0.0, 0.0, -far), yaw),
                Some(steed()),
            );
            battle.fighters[1].health = 0.0;
            battle.fighters[rider].mind = None;
            let horse = battle.fighters[rider].partner.unwrap();
            let strength = battle.fighters[0].talent.strength * battle.rules.tuning.strength_point;
            let events = blow(&mut battle, way);
            let hits: Vec<(usize, f32)> = (events.iter())
                .filter_map(|e| match e {
                    Event::Hit { victim, raw, .. } => Some((*victim, *raw - strength)),
                    _ => None,
                })
                .collect();
            let victims: Vec<usize> = hits.iter().map(|h| h.0).collect();
            assert_eq!(victims, [horse, rider], "{way:?}: {hits:?}");
            hits[1].1
        };
        let (half, whole) = (struck(0.5), struck(1.0));
        assert!((half / whole - 0.5).abs() < 0.01, "{way:?}: {half} {whole}");
    }
}

#[test]
fn javelins_leave_the_hand_after_a_moment() {
    let mut battle = battle();
    let mut javelin = bow();
    javelin.shooting = Style::Javelin;
    javelin.both_hands = false;
    javelin.shot.as_mut().unwrap().thrown = true;
    let mut thrower = armed(vec![javelin], 0, Vec3::ZERO, 0.0);
    thrower.mind = None;
    battle.join(thrower, None);
    battle.fighters[0].wish.attack = Some(Way::Over);
    run(&mut battle, 1.0);
    battle.fighters[0].wish.attack = None;
    let shot = |events: &[Event]| events.iter().any(|e| matches!(e, Event::Shot(0)));
    assert!(!shot(&run(&mut battle, 0.2)));
    assert!(shot(&run(&mut battle, 0.1)));
}

/// The enemy runs behind a friend while the arm swings: the throw goes where
/// the line was free.
#[test]
fn a_throw_under_way_does_not_turn_onto_a_friend() {
    let mut battle = battle();
    let mut javelin = bow();
    javelin.shooting = Style::Javelin;
    javelin.both_hands = false;
    javelin.shot.as_mut().unwrap().thrown = true;
    battle.join(armed(vec![javelin], 0, Vec3::ZERO, 0.0), None);
    for (team, at) in [
        (1, Vec3::new(0.0, 0.0, -10.0)),
        (0, Vec3::new(3.0, 0.0, -5.0)),
    ] {
        let mut fighter = armed(vec![sword()], team, at, 0.0);
        fighter.mind = None;
        battle.join(fighter, None);
    }
    while !matches!(battle.fighters[0].act, Act::Release { spent: false, .. }) {
        run(&mut battle, TICK);
        assert!(battle.seconds < 5.0, "{:?}", battle.fighters[0].act);
    }
    battle.fighters[1].feet.x = 6.0;
    let events = run(&mut battle, 1.0);
    assert!(events.iter().any(|e| matches!(e, Event::Shot(0))));
    let volleys = battle.volleys[&0];
    assert_eq!((volleys.shot, volleys.friends), (1, 0), "{volleys:?}");
}

#[test]
#[ignore = "needs the game"]
fn weapons_of_native_have_their_properties() {
    let dir = std::env::var_os("WARBAND_DIR").expect("WARBAND_DIR");
    let game = warhorn_vfs::GameDir::discover(Some(std::path::Path::new(&dir))).unwrap();
    let module = warhorn_data::module::load(&game, "Native").unwrap();
    // Breaks shields, has a penalty with a shield, can be used on a horse.
    for (id, wanted) in [
        ("itm_sword_medieval_a", [false, false, true]),
        ("itm_one_handed_war_axe_a", [true, false, true]),
        ("itm_staff", [false, true, true]),
        ("itm_pike", [false, true, false]),
    ] {
        let index = module.items.iter().position(|i| i.id == id).unwrap();
        let weapon = Weapon::new(index as i64, &module.items[index]).unwrap();
        let found = [
            weapon.breaks_shields,
            weapon.shield_penalty,
            weapon.on_horseback,
        ];
        assert_eq!(found, wanted, "{id}");
    }
}

#[test]
fn a_rider_is_off_the_horse_that_falls() {
    let mut battle = battle();
    let mut rider = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    (rider.mind, rider.is_hero) = (None, true);
    let rider = battle.join(rider, Some(steed()));
    let horse = battle.fighters[rider].partner.unwrap();
    battle.hurt(horse, None, 1000.0, false);
    let lost = Event::Dismounted { rider, horse };
    let at = battle.events.iter().position(|e| *e == lost);
    // After the horse has fallen.
    assert_eq!(at, Some(1), "{:?}", battle.events);
    // A rider who is killed does not get off.
    let mut other = armed(vec![sword()], 0, Vec3::X * 5.0, 0.0);
    other.mind = None;
    let other = battle.join(other, Some(steed()));
    battle.events.clear();
    battle.hurt(other, None, 1000.0, false);
    assert!(!(battle.events.iter()).any(|e| matches!(e, Event::Dismounted { .. })));
}

#[test]
fn a_shield_with_scripts_waits_for_their_word() {
    let mut battle = duel(1.4);
    let victim = &mut battle.fighters[1];
    victim.gear.shield = Some(Shield {
        asks: true,
        ..shield()
    });
    victim.wish.guard = Some(Way::Over);
    run(&mut battle, 0.3);
    let events = blow(&mut battle, Way::Over);
    let told = events.iter().find_map(|e| match *e {
        Event::ShieldHit {
            holder,
            striker,
            damage,
            weapon,
            missile,
        } => Some((holder, striker, damage, weapon, missile)),
        _ => None,
    });
    let (holder, striker, damage, weapon, missile) = told.unwrap();
    assert_eq!((holder, striker, weapon, missile), (1, 0, 1, -1));
    // Nothing is lost until someone says how much.
    let shield = |battle: &Battle| battle.fighters[1].gear.shield.as_ref().unwrap().hit_points;
    assert_eq!(shield(&battle), 200.0);
    let loss = battle.shield_loss(1, damage);
    assert!(loss > 0.0);
    battle.wear_shield(1, loss);
    assert_eq!(shield(&battle), 200.0 - loss);
    battle.wear_shield(1, 1000.0);
    assert!(battle.fighters[1].gear.shield.is_none());
    assert_eq!(battle.events, [Event::ShieldBroken(1)]);
}

/// Flat land with a post in front of the first fighter.
struct Post;

impl Scenery for Post {
    fn obstacle(&self, from: Vec3, to: Vec3) -> Option<f32> {
        // A wall across the whole field.
        let at = -1.0;
        let through = (from.z - at) * (to.z - at) <= 0.0 && from.z != to.z;
        through.then(|| from.distance(to) * (from.z - at) / (from.z - to.z))
    }

    fn route(&self, _: Vec3, _: Vec3) -> Option<Vec<Vec3>> {
        None
    }

    fn edge(&self, _: Vec3) -> f32 {
        100.0
    }

    fn has_targets(&self) -> bool {
        true
    }

    fn target(&self, from: Vec3, to: Vec3) -> Option<usize> {
        self.obstacle(from, to).map(|_| 3)
    }
}

#[test]
fn blows_and_missiles_meet_the_props_of_a_scene() {
    let struck = |weapon: Weapon, way| {
        let mut battle = battle();
        let mut fighter = armed(vec![weapon], 0, Vec3::ZERO, 0.0);
        fighter.mind = None;
        battle.join(fighter, None);
        battle.fighters[0].wish.attack = Some(way);
        let mut events = Vec::new();
        for tick in 0..240 {
            if tick == 90 {
                battle.fighters[0].wish.attack = None;
            }
            battle.tick(TICK, &Post);
            events.append(&mut battle.events);
        }
        (events.into_iter())
            .filter_map(|e| match e {
                Event::PropHit {
                    prop,
                    damage,
                    missile,
                    ..
                } => Some((prop, damage > 0.0, missile)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    // A blow ends on the first thing that it meets, and does so once.
    assert_eq!(struck(sword(), Way::Over), [(3, true, false)]);
    assert_eq!(struck(sword(), Way::Thrust), [(3, true, false)]);
    assert_eq!(struck(bow(), Way::Thrust), [(3, true, true)]);
}

#[test]
fn the_string_is_drawn_as_long_as_the_attack_is_held() {
    let mut battle = battle();
    let mut fighter = armed(vec![bow()], 0, Vec3::ZERO, 0.0);
    fighter.mind = None;
    battle.join(fighter, None);
    assert_eq!(battle.drawn(0), 0.0);
    battle.fighters[0].wish.attack = Some(Way::Over);
    run(&mut battle, 0.2);
    let early = battle.drawn(0);
    run(&mut battle, 3.0);
    assert!(early > 0.0 && early < 1.0, "{early}");
    assert_eq!(battle.drawn(0), 1.0);
    battle.fighters[0].wish.attack = None;
    run(&mut battle, 0.1);
    assert_eq!(battle.drawn(0), 0.0, "let go");
}

/// Flat land whose scripts have something to say about every hit.
#[derive(Default)]
struct Scripts {
    heard: std::sync::Mutex<Vec<Struck>>,
    damage: Option<f32>,
    health: Vec<(usize, f32)>,
}

impl Scripts {
    fn run(&self, battle: &mut Battle, seconds: f32) {
        for _ in 0..(seconds / TICK).round() as usize {
            battle.tick(TICK, self);
            battle.drift(TICK);
        }
    }

    fn heard(&self) -> Vec<(usize, Option<usize>, i64)> {
        let heard = self.heard.lock().unwrap();
        (heard.iter())
            .map(|s| (s.victim, s.attacker, s.weapon))
            .collect()
    }
}

impl Scenery for Scripts {
    fn obstacle(&self, from: Vec3, to: Vec3) -> Option<f32> {
        Plain.obstacle(from, to)
    }

    fn route(&self, _: Vec3, _: Vec3) -> Option<Vec<Vec3>> {
        None
    }

    fn edge(&self, _: Vec3) -> f32 {
        f32::MAX
    }

    fn hit(&self, _: &Battle, struck: &Struck) -> Option<Verdict> {
        self.heard.lock().unwrap().push(*struck);
        Some(Verdict {
            damage: self.damage,
            health: self.health.clone(),
        })
    }
}

#[test]
fn the_damage_of_a_blow_is_what_the_scripts_say() {
    let strike = |scripts: &Scripts| {
        let mut battle = duel(1.4);
        battle.fighters[0].wish.attack = Some(Way::Over);
        scripts.run(&mut battle, 0.5);
        battle.fighters[0].wish.attack = None;
        scripts.run(&mut battle, 0.8);
        (battle.fighters[1].health, battle.fighters[1].full)
    };
    let silent = Scripts::default();
    let (health, full) = strike(&silent);
    assert!(health < full);
    assert_eq!(silent.heard(), [(1, Some(0), 1)]);
    // Nothing that is said changes nothing.
    let mut plain = duel(1.4);
    blow(&mut plain, Way::Over);
    assert_eq!(plain.fighters[1].health, health);
    let spared = Scripts {
        damage: Some(0.0),
        ..Scripts::default()
    };
    assert_eq!(strike(&spared).0, full);
    // There is no limit.
    let deadly = Scripts {
        damage: Some(100_000.0),
        ..Scripts::default()
    };
    assert_eq!(strike(&deadly).0, 0.0);
}

#[test]
fn other_hit_points_are_given_before_the_damage_is_taken() {
    let mut battle = duel(1.4);
    battle.fighters[1].health = 5.0;
    let scripts = Scripts {
        damage: Some(10.0),
        health: vec![(1, 30.0)],
        ..Scripts::default()
    };
    battle.deal(&scripts, 1, Some(0), 3.0, -1);
    assert_eq!(battle.fighters[1].health, 20.0);
}

#[test]
fn an_arrow_is_told_with_its_bow_and_a_fall_with_nothing() {
    let mut battle = battle();
    battle.join(armed(vec![bow()], 0, Vec3::ZERO, 0.0), None);
    let mut target = armed(vec![sword()], 1, Vec3::NEG_Z * 10.0, 0.0);
    target.mind = None;
    battle.join(target, None);
    let scripts = Scripts {
        damage: Some(0.0),
        ..Scripts::default()
    };
    scripts.run(&mut battle, 6.0);
    assert_eq!(scripts.heard()[0], (1, Some(0), 3));

    let mut battle = self::battle();
    let mut rider = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    (rider.mind, rider.is_hero) = (None, true);
    let rider = battle.join(rider, Some(steed()));
    let horse = battle.fighters[rider].partner.unwrap();
    let scripts = Scripts::default();
    battle.fighters[horse].velocity = Vec3::NEG_Z * 8.0;
    battle.deal(&scripts, horse, None, 1000.0, -1);
    assert_eq!(scripts.heard(), [(horse, None, -1), (rider, None, -1)]);
}

#[test]
fn a_charge_is_told_as_that_of_the_horse() {
    let mut battle = battle();
    let mut rider = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    rider.mind = None;
    let rider = battle.join(rider, Some(steed()));
    let horse = battle.fighters[rider].partner.unwrap();
    let mut walker = armed(vec![sword()], 1, Vec3::NEG_Z * 1.2, 0.0);
    walker.mind = None;
    let walker = battle.join(walker, None);
    battle.fighters[horse].velocity = Vec3::NEG_Z * 8.0;
    battle.survey();
    let scripts = Scripts::default();
    battle.trample(&scripts);
    assert_eq!(scripts.heard(), [(walker, Some(horse), -1)]);
}

/// How often a shield stops a blow from above that is heavy enough to crush,
/// of so many.
fn heavy_blows_stopped(mounted: bool) -> usize {
    let mut stopped = 0;
    for seed in 0..40 {
        let mut battle = Battle::new(Rules::default(), Moves::simple(), seed);
        let mut hammer = sword();
        (hammer.crushes, hammer.weight) = (true, 30.0);
        hammer.swing.as_mut().unwrap().amount = 200.0;
        hammer = hammer.with_capabilities(0xf);
        let mut striker = armed(vec![hammer], 0, Vec3::ZERO, 0.0);
        let at = Vec3::NEG_Z * 1.4;
        let mut guard = armed(vec![sword()], 1, at, std::f32::consts::PI);
        guard.gear.shield = Some(shield());
        (striker.mind, guard.mind) = (None, None);
        battle.join(striker, mounted.then(steed));
        let victim = battle.fighters.len();
        battle.join(guard, None);
        battle.fighters[victim].wish.guard = Some(Way::Over);
        let events = blow(&mut battle, Way::Over);
        stopped +=
            usize::from((events.iter()).any(|e| matches!(e, Event::Blocked { shield: true, .. })));
    }
    stopped
}

#[test]
fn no_shield_stops_a_heavy_blow_from_horseback() {
    assert_eq!(heavy_blows_stopped(true), 0);
    // About one in six on foot.
    assert!((1..16).contains(&heavy_blows_stopped(false)));
}

/// Someone on foot, without a mind, next to a horse without a rider.
fn beside_a_horse() -> Battle {
    let mut battle = battle();
    let mut fighter = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    fighter.mind = None;
    battle.join(fighter, None);
    battle
        .fighters
        .push(Fighter::horse(steed(), 1, Vec3::X * 1.2, 0.5));
    battle
}

fn saddled(events: &[Event]) -> Vec<Event> {
    (events.iter())
        .filter(|e| matches!(e, Event::Mounted { .. } | Event::Dismounted { .. }))
        .cloned()
        .collect()
}

#[test]
fn mounting_takes_as_long_as_in_the_original() {
    let mut battle = beside_a_horse();
    assert_eq!(battle.horse_in_reach(0), Some(1));
    battle.fighters[0].wish.saddle = Some(Saddle::On(1));
    let before = run(&mut battle, MOUNTING - 0.1);
    assert_eq!(battle.fighters[0].act, Act::Mounting(1));
    assert!(saddled(&before).is_empty() && !battle.fighters[0].is_rider());
    let after = run(&mut battle, 0.2);
    assert_eq!(saddled(&after), [Event::Mounted { rider: 0, horse: 1 }]);
    let (rider, horse) = (&battle.fighters[0], &battle.fighters[1]);
    assert!(rider.is_rider());
    assert_eq!((rider.partner, horse.partner), (Some(1), Some(0)));
    assert_eq!((horse.team, rider.feet), (0, horse.feet));

    // And off again, to the left of the horse.
    assert!(battle.can_dismount(0));
    battle.fighters[0].wish.saddle = Some(Saddle::Off);
    let before = run(&mut battle, DISMOUNTING - 0.1);
    assert!(battle.fighters[0].is_rider() && saddled(&before).is_empty());
    let after = run(&mut battle, 0.2);
    assert_eq!(saddled(&after), [Event::Dismounted { rider: 0, horse: 1 }]);
    let (rider, horse) = (&battle.fighters[0], &battle.fighters[1]);
    assert!(!rider.is_rider() && horse.partner.is_none() && !horse.lost_rider);
    let left = Quat::from_rotation_y(horse.yaw) * Vec3::NEG_X;
    assert!(
        (rider.feet - horse.feet).dot(left) > 0.5,
        "{:?}",
        rider.feet
    );
}

#[test]
fn not_everyone_gets_on_every_horse() {
    let mut battle = beside_a_horse();
    let ask = |battle: &mut Battle| battle.saddle(0, Saddle::On(1));
    // Too far, too wild, too fast, and taken.
    battle.fighters[1].feet = Vec3::X * 3.0;
    assert_eq!(battle.horse_in_reach(0), None);
    assert!(!ask(&mut battle));
    battle.fighters[1].feet = Vec3::X * 1.2;
    battle.fighters[1].steed.as_mut().unwrap().difficulty = 3.0;
    assert!(!ask(&mut battle));
    battle.fighters[0].talent.riding = 3.0;
    battle.fighters[1].velocity = Vec3::Z * 4.0;
    assert!(!ask(&mut battle));
    battle.fighters[1].velocity = Vec3::ZERO;
    battle.fighters[1].partner = Some(0);
    assert!(!ask(&mut battle));
    battle.fighters[1].partner = None;
    assert!(ask(&mut battle));
    // Nobody else can get on it meanwhile.
    let mut other = armed(vec![sword()], 0, Vec3::X * 2.0, 0.0);
    other.talent.riding = 5.0;
    let other = battle.join(other, None);
    assert!(!battle.can_ride(other, 1));
    // A blow on the way up stops it, and the horse can be had again.
    battle.fighters[0].start(Act::Hurt {
        part: Part::Body,
        side: Side::Left,
    });
    assert!(battle.can_ride(other, 1));
    let events = run(&mut battle, 3.0);
    assert!(!saddled(&events).contains(&Event::Mounted { rider: 0, horse: 1 }));
}

#[test]
fn computer_fighters_mind_the_riding_orders() {
    let mut battle = battle();
    let fighter = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    battle.join(fighter, None);
    battle
        .fighters
        .push(Fighter::horse(steed(), 0, Vec3::NEG_Z * 12.0, 0.0));
    let order = |battle: &mut Battle, riding: i64| {
        let orders = Orders {
            riding,
            ..Orders::default()
        };
        battle.orders = vec![vec![orders; 9]];
    };
    // Told nothing, they leave horses alone.
    order(&mut battle, riding::FREE);
    run(&mut battle, 5.0);
    assert!(!battle.fighters[0].is_rider());
    order(&mut battle, riding::MOUNT);
    let events = run(&mut battle, 12.0);
    assert_eq!(saddled(&events), [Event::Mounted { rider: 0, horse: 1 }]);
    order(&mut battle, riding::DISMOUNT);
    let events = run(&mut battle, 6.0);
    assert_eq!(saddled(&events), [Event::Dismounted { rider: 0, horse: 1 }]);
    assert!(!battle.fighters[0].is_rider());
}

#[test]
fn a_lost_horse_is_replaced_by_another() {
    let mut battle = battle();
    let rider = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    battle.join(rider, Some(steed()));
    battle
        .fighters
        .push(Fighter::horse(steed(), 0, Vec3::NEG_Z * 8.0, 0.0));
    let orders = Orders {
        riding: riding::MOUNT,
        ..Orders::default()
    };
    battle.orders = vec![vec![orders; 9]];
    battle.hurt(1, None, 500.0, false);
    let events = run(&mut battle, 15.0);
    // Falling counts as getting off, as in the original.
    let lost = Event::Dismounted { rider: 0, horse: 1 };
    assert_eq!(
        saddled(&events),
        [lost, Event::Mounted { rider: 0, horse: 2 }]
    );
}

#[test]
fn scripts_set_two_of_one_team_against_each_other() {
    let mut battle = duel(1.2);
    battle.fighters[1].team = 0;
    assert!(!battle.foes(0, 1));
    assert!(hits(&blow(&mut battle, Way::Over)).is_empty());
    battle.grudges.insert((0, 1), true);
    assert!(battle.foes(0, 1) && battle.foes(1, 0));
    assert_eq!(hits(&blow(&mut battle, Way::Over)).len(), 1);
    // And friends although their teams are not.
    let mut battle = duel(1.2);
    battle.grudges.insert((0, 1), false);
    assert!(hits(&blow(&mut battle, Way::Over)).is_empty());
}

#[test]
fn the_spared_are_only_knocked_down_and_a_modifier_scales_harm() {
    for _ in 0..20 {
        let mut battle = duel(1.2);
        battle.fighters[1].spared = true;
        battle.hurt(1, Some(0), 500.0, false);
        assert_eq!(battle.fighters[1].fate, Fate::Wounded);
    }
    let mut battle = duel(1.2);
    let full = battle.fighters[1].health;
    battle.fighters[0].power = 0.5;
    battle.hurt(1, Some(0), 20.0, false);
    assert_eq!(battle.fighters[1].health, full - 10.0);
}

/// A javelin of this many throws, which is a spear in the hand, too.
fn javelins(left: i64) -> Fighter {
    let mut spear = lance();
    spear.item = 9;
    (spear.couches, spear.reach) = (false, 1.0);
    let mut javelin = Weapon::fists();
    javelin.item = 8;
    javelin.proficiency = Proficiency::Throwing;
    javelin.shooting = Style::Javelin;
    javelin.shot = Some(Shot {
        rating: 25.0,
        needs: 0.0,
        harm: Harm::new(256 + 30).unwrap(),
        reloads: false,
        thrown: true,
    });
    javelin.other = Some(Box::new(spear));
    let mut fighter = armed(vec![javelin], 0, Vec3::ZERO, 0.0);
    let feed = fighter.gear.ammunition[0].as_mut().unwrap();
    (feed.item, feed.kind, feed.left, feed.full) = (8, crate::outfit::THROWN, left, 4);
    fighter.mind = None;
    fighter
}

#[test]
fn who_drops_a_bow_drops_the_arrows() {
    let mut fighter = armed(vec![sword(), bow()], 0, Vec3::ZERO, 0.0);
    fighter.gear.shield = Some(shield());
    fighter.held = Some(1);
    let dropped = fighter.drop_weapon();
    let arrows = Dropped {
        item: 6,
        left: Some(30),
    };
    assert_eq!(
        dropped,
        [
            Dropped {
                item: 3,
                left: None
            },
            arrows
        ]
    );
    assert_eq!((fighter.held, fighter.gear.weapons.len()), (None, 1));
    assert_eq!(fighter.drop_weapon(), []);
    // The shield goes with what is left of it.
    fighter.gear.shield.as_mut().unwrap().hit_points = 41.5;
    let shield = Dropped {
        item: 4,
        left: Some(42),
    };
    assert_eq!(fighter.drop_shield(), Some(shield));
}

#[test]
fn the_fallen_let_go_of_what_was_in_their_hands() {
    let mut fighter = armed(vec![sword(), lance()], 0, Vec3::ZERO, 0.0);
    fighter.gear.shield = Some(shield());
    fighter.held = Some(0);
    let items: Vec<i64> = fighter.disarm().iter().map(|d| d.item).collect();
    assert_eq!(items, [1, 4]);
    // The lance on the back stays, and so does a shield that was not on the
    // arm.
    assert_eq!(fighter.gear.weapons.len(), 1);
    let mut archer = armed(vec![bow()], 0, Vec3::ZERO, 0.0);
    archer.gear.shield = Some(shield());
    archer.held = Some(0);
    let items: Vec<i64> = archer.disarm().iter().map(|d| d.item).collect();
    assert_eq!(items, [3, 6]);
    assert!(archer.gear.shield.is_some());
}

#[test]
fn a_javelin_is_a_spear_too_while_there_is_one() {
    let mut fighter = javelins(2);
    fighter.held = Some(0);
    let mut battle = battle();
    battle.join(fighter, None);
    battle.fighters[0].wish.switch = true;
    run(&mut battle, 1.0);
    let held = battle.fighters[0].weapon();
    assert_eq!((held.item, held.shot.is_some()), (9, false));
    assert_eq!(held.base_item(), 8);
    // And back, to drop them as what they were.
    battle.fighters[0].wish.switch = true;
    run(&mut battle, 1.0);
    assert_eq!(battle.fighters[0].weapon().item, 8);
    let javelins = Dropped {
        item: 8,
        left: Some(2),
    };
    assert_eq!(battle.fighters[0].drop_weapon(), [javelins]);
    // Without a javelin left there is no spear either.
    let mut empty = javelins_held(0);
    assert!(!empty.turn_weapon());
}

fn javelins_held(left: i64) -> Fighter {
    let mut fighter = javelins(left);
    fighter.held = Some(0);
    fighter
}

#[test]
fn what_begins_after_standing_around_takes_its_time() {
    let mut fighter = javelins(2);
    fighter.held = Some(0);
    let mut battle = battle();
    battle.join(fighter, None);
    run(&mut battle, 2.0);
    battle.fighters[0].wish.switch = true;
    run(&mut battle, TICK);
    assert_eq!(battle.fighters[0].act, Act::Draw(0));
    run(&mut battle, 2.0);
    battle.fighters[0].wish.kick = true;
    run(&mut battle, 0.2);
    assert!(matches!(battle.fighters[0].act, Act::Kick { .. }));
}

/// A blow is broken off by a guard that is asked for in its first half, and
/// that of an unbalanced weapon comes 0.067 s later, which moves the limit.
#[test]
fn a_guard_breaks_off_a_blow_that_has_not_gone_far() {
    for (unbalanced, late, broken) in [
        (false, -0.2, true),
        (false, -0.05, true),
        (false, 0.01, false),
        (false, 0.1, false),
        (true, -0.2, true),
        (true, -0.1, true),
        (true, -0.05, false),
        (true, 0.1, false),
    ] {
        let mut weapon = sword();
        weapon.unbalanced = unbalanced;
        let mut fighter = armed(vec![weapon], 0, Vec3::ZERO, 0.0);
        (fighter.mind, fighter.held) = (None, Some(0));
        let mut battle = battle();
        battle.join(fighter, None);
        let pace = battle.quickness(0);
        let release = (battle.moves).blow(battle.fighters[0].style(), Way::Right, false);
        let half = release.release / pace * BREAKS_OFF;
        battle.fighters[0].wish.attack = Some(Way::Right);
        run(&mut battle, 1.0);
        battle.fighters[0].wish.attack = None;
        run(&mut battle, TICK);
        assert!(matches!(battle.fighters[0].act, Act::Release { .. }));
        // Asked for so long before or after the middle of the blow.
        while battle.fighters[0].time < half + late - TICK / 2.0 {
            run(&mut battle, TICK);
        }
        battle.fighters[0].wish.guard = Some(Way::Over);
        let mut frames = 0;
        let released = loop {
            run(&mut battle, TICK);
            frames += 1;
            match battle.fighters[0].act {
                Act::Guard(_) => break false,
                Act::Release { .. } if frames < 120 => {}
                _ => break true,
            }
        };
        let case = format!(
            "unbalanced {unbalanced}, {late}: {:?}",
            battle.fighters[0].act
        );
        if broken {
            // In the next frame, or four frames later.
            assert!(!released, "{case}");
            assert_eq!(frames, if unbalanced { 5 } else { 1 }, "{case}");
        } else {
            run(&mut battle, TICK);
            assert!(matches!(battle.fighters[0].act, Act::Guard(_)), "{case}");
            assert!(frames > 5, "{case}");
        }
    }
}

/// Kicks a victim who stands so far away, so many degrees to the left of
/// where the kicker looks.
fn kicked(distance: f32, degrees: f32) -> (Battle, Vec<Event>) {
    let mut battle = battle();
    let way = Quat::from_rotation_y(degrees.to_radians()) * Vec3::NEG_Z;
    for (team, at) in [(0, Vec3::ZERO), (1, way * distance)] {
        let mut fighter = armed(vec![sword()], team, at, 0.0);
        (fighter.mind, fighter.gear.armor) = (None, [0.0; 3]);
        fighter.pinned = false;
        battle.join(fighter, None);
    }
    battle.fighters[0].wish.kick = true;
    // Nobody is moved apart before the kick.
    let events = run(&mut battle, KICK_LANDS + 0.1);
    (battle, events)
}

#[test]
fn a_kick_reaches_a_meter_and_a_narrow_angle() {
    for (distance, degrees, met) in [
        (0.7, 0.0, true),
        (1.0, 0.0, true),
        (1.04, 0.0, false),
        (1.2, 0.0, false),
        (0.7, 15.0, true),
        (0.7, -15.0, true),
        (0.7, -30.0, true),
        (0.7, 30.0, false),
        (0.7, 45.0, false),
        (0.7, -45.0, false),
        (0.7, 90.0, false),
        (0.7, -90.0, false),
    ] {
        let (_, events) = kicked(distance, degrees);
        assert_eq!(!hits(&events).is_empty(), met, "{distance} m, {degrees}");
    }
}

#[test]
fn a_kick_lands_after_0_35_seconds_and_pushes_who_reels() {
    let mut battle = duel(0.7);
    battle.fighters[0].wish.kick = true;
    assert!(hits(&run(&mut battle, 0.33)).is_empty());
    assert_eq!(hits(&run(&mut battle, 0.05)).len(), 1);
    assert_eq!(battle.fighters[1].act, Act::Reels);
    // The kick takes 0.7 s, the reeling 0.85 s from when it lands.
    run(&mut battle, 0.34);
    assert_eq!(battle.fighters[0].act, Act::Free);
    let pushed = -0.7 - battle.fighters[1].feet.z;
    run(&mut battle, 0.4);
    assert_eq!(battle.fighters[1].act, Act::Reels);
    let after = -0.7 - battle.fighters[1].feet.z;
    assert!((1.5..=2.0).contains(&after), "{pushed} then {after}");
    run(&mut battle, 0.15);
    assert_eq!(battle.fighters[1].act, Act::Free);

    // Someone who comes near a little later is still met.
    let mut battle = duel(3.0);
    battle.fighters[0].wish.kick = true;
    run(&mut battle, KICK_LANDS + 0.03);
    battle.fighters[1].feet = Vec3::NEG_Z * 0.8;
    assert_eq!(hits(&run(&mut battle, 0.1)).len(), 1);
}

#[test]
fn a_kick_goes_by_strength_and_armor_alone() {
    let harm = |strength: f32, armor: f32, seed: u64| {
        let (mut battle, _) = kicked(3.0, 0.0);
        battle.random = Random::new(seed);
        battle.fighters[0].talent.strength = strength;
        battle.fighters[0].talent.power_strike = 10.0;
        battle.fighters[0].talent.proficiencies = [450.0; 7];
        battle.fighters[1].feet = Vec3::NEG_Z * 0.7;
        battle.fighters[1].gear.armor = [armor; 3];
        battle.fighters[0].start(Act::Free);
        battle.fighters[0].wish.kick = true;
        let events = run(&mut battle, KICK_LANDS + 0.1);
        hits(&events)[0].1
    };
    // What was measured without armor: strength, least and most.
    for (strength, least, most) in [
        (3.0, 4.0, 4.0),
        (10.0, 6.0, 6.0),
        (30.0, 12.0, 13.0),
        (60.0, 21.0, 23.0),
    ] {
        for seed in 0..50 {
            let damage = harm(strength, 0.0, seed);
            assert!((least..=most).contains(&damage), "{strength}: {damage}");
        }
    }
    // Behind armor, the middle of many is within what was measured.
    for (strength, armor, least, most) in [
        (40.0, 5.0, 12.0, 14.0),
        (40.0, 10.0, 10.0, 13.0),
        (40.0, 20.0, 6.0, 9.0),
        (10.0, 50.0, 0.0, 0.0),
    ] {
        let sum: f32 = (0..200).map(|seed| harm(strength, armor, seed)).sum();
        let middle = sum / 200.0;
        assert!((least..=most).contains(&middle), "{armor}: {middle}");
    }
}

#[test]
fn no_guard_helps_against_a_kick() {
    for readied in [false, true] {
        let mut battle = duel(0.7);
        battle.fighters[1].gear.shield = Some(shield());
        if readied {
            battle.fighters[1].wish.attack = Some(Way::Over);
        } else {
            battle.fighters[1].wish.guard = Some(Way::Over);
        }
        run(&mut battle, 0.5);
        battle.fighters[0].wish.kick = true;
        let events = run(&mut battle, KICK_LANDS + 0.05);
        assert_eq!(hits(&events).len(), 1, "readied: {readied}");
        assert_eq!(battle.fighters[1].act, Act::Reels);
        let shield = battle.fighters[1].gear.shield.as_ref().unwrap();
        assert_eq!(shield.hit_points, 200.0);
    }
    // Also without damage.
    let mut battle = duel(0.7);
    battle.fighters[1].gear.armor = [500.0; 3];
    battle.fighters[0].wish.kick = true;
    run(&mut battle, KICK_LANDS + 0.05);
    assert_eq!(battle.fighters[1].health, battle.fighters[1].full);
    assert_eq!(battle.fighters[1].act, Act::Reels);

    // Scripts may forbid it.
    battle.fighters[0].kick_allowed = false;
    battle.fighters[0].start(Act::Free);
    assert!(!battle.fighters[0].start_kick());
}

#[test]
fn javelins_that_are_spears_too_are_taken_as_spears_up_close() {
    let held = |battle: &Battle| battle.fighters[0].weapon().item;
    let set = |distance: f32| {
        let mut battle = battle();
        let mut thrower = javelins(3);
        (thrower.held, thrower.mind) = (Some(0), Some(Mind::default()));
        let feed = thrower.gear.ammunition[0].as_mut().unwrap();
        (feed.left, feed.full) = (30, 30);
        battle.join(thrower, None);
        let mut enemy = armed(vec![sword()], 1, Vec3::NEG_Z * distance, 0.0);
        enemy.mind = None;
        (enemy.pinned, enemy.health, enemy.full) = (true, 1e6, 1e6);
        battle.join(enemy, None);
        battle
    };
    // Within 3 m at the first look: the spear at once.
    for distance in [1.0, 2.0, 2.9] {
        let mut battle = set(distance);
        run(&mut battle, 1.0);
        assert_eq!(held(&battle), 9, "{distance}");
    }
    // From farther away they throw, and change at about 2 m.
    for distance in [6.9, 12.0] {
        let mut battle = set(distance);
        run(&mut battle, 1.0);
        assert_eq!(held(&battle), 8, "{distance}");
        for (near, item) in [(2.6, 8), (1.8, 9)] {
            battle.fighters[1].feet = battle.fighters[0].feet + Vec3::NEG_Z * near;
            // A throw that is under way ends first.
            run(&mut battle, 4.0);
            assert_eq!(held(&battle), item, "{distance}, then {near}");
        }
    }
    // With the last javelin the spear is gone too.
    let mut battle = set(12.0);
    battle.fighters[0].gear.ammunition[0].as_mut().unwrap().left = 1;
    run(&mut battle, 6.0);
    assert_eq!(battle.fighters[0].held, None);
}

#[test]
fn a_second_shield_goes_to_the_arm() {
    let mut fighter = armed(vec![sword()], 0, Vec3::ZERO, 0.0);
    let mut worn = shield();
    worn.hit_points = 50.0;
    fighter.gear.shield = Some(worn);
    let mut second = shield();
    second.item = 7;
    let found = Gear {
        shield: Some(second),
        ..Gear::default()
    };
    fighter.take(found, None);
    assert_eq!(fighter.gear.shield.as_ref().map(|s| s.item), Some(7));
    assert_eq!(fighter.gear.spare.len(), 1);
    // Dropped, the first one is on the arm again, as worn as it was.
    assert_eq!(fighter.drop_shield().map(|d| d.item), Some(7));
    assert_eq!(
        fighter.gear.shield.as_ref().map(|s| s.hit_points),
        Some(50.0)
    );
    // The fallen let go of the one on the arm alone.
    let found = Gear {
        shield: Some(shield()),
        ..Gear::default()
    };
    fighter.take(found, None);
    assert_eq!(fighter.disarm().len(), 2);
    assert!(fighter.gear.shield.is_none() && fighter.gear.spare.len() == 1);
}
