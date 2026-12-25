//! What soldiers take from what they own, asked again with more pieces of a
//! kind, because the first experiments did not show how the chances of several
//! pieces hang together.
use super::*;

/// Pieces of a kind, at most. Each is worth twice as much as the one before.
const MOST: usize = 6;
/// How many of a kind come at once, and for how many seconds.
const AT_ONCE: i64 = 3;
const SECONDS: i64 = 60;

/// Lets soldiers appear, writes down what they have on and takes them away.
fn look(line: i64, kinds: &[(i64, i64)]) -> Block {
    let (agent, round, limit) = (local(0), local(1), local(2));
    let slots: Vec<i64> = (0..6).map(|s| local(10 + s)).collect();
    let mut out = code![set_fixed_point_multiplier(100);];
    for (index, &(kind, troop)) in kinds.iter().enumerate() {
        out.extend(code![assign(limit, AT_ONCE); try_for_range(round, 0, limit);]);
        out.extend(at(1, [3000 + index as i64 * 500, 3000], 0));
        out.extend(code![
            set_spawn_position(1);
            spawn_agent(tagged(TROOP, troop as usize));
            assign(agent, reg(0));
        ]);
        for (at, slot) in slots.iter().enumerate() {
            out.extend(code![agent_get_item_slot(*slot, agent, at as i64);]);
        }
        let mut values = vec![kind];
        values.extend(&slots);
        out.extend(say(line, about::EQUIPMENT, &values));
        out.extend(code![agent_fade_out(agent); try_end();]);
    }
    out
}

impl Builder<'_> {
    fn gear(&mut self, like: &str, count: usize, flags: i64) -> Option<Vec<i64>> {
        (0..count)
            .map(|n| {
                self.shop.make(like, |item| {
                    item.value = 100 << n;
                    item.stats[stat::DIFFICULTY] = 0;
                    item.flags = item.flags & 0xff | flags;
                })
            })
            .collect()
    }

    /// A mission in which all of these come again and again.
    fn parade(
        &mut self,
        id: &'static str,
        owners: &[(String, Person)],
        first: Block,
    ) -> Option<()> {
        let mut kinds = Vec::new();
        for (name, who) in owners {
            let troop = self.troop(who)?;
            kinds.push((self.kind(format!("owns: {name}")), troop));
        }
        self.missions.push(Mission {
            id,
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: SECONDS,
            triggers: vec![(0.0, ONCE, first), (0.25, ALWAYS, look(self.line, &kinds))],
        });
        Some(())
    }

    pub(super) fn outfits(&mut self) -> Option<()> {
        use flag::{ARMOR, HERO, POLEARM, RANGED, SHIELD};
        let coats = self.gear("itm_leather_jerkin", MOST, 0xf00)?;
        let hats = self.gear("itm_leather_cap", 2, 0)?;
        let swords = self.gear(SWORD, 5, PRIMARY)?;
        let spears = self.gear("itm_spear", 3, PRIMARY)?;
        let shields = self.gear("itm_tab_shield_round_a", 3, 0)?;
        let javelins = self.gear("itm_javelin", 3, PRIMARY)?;
        let bow = self.gear("itm_war_bow", 1, PRIMARY | BOTH_HANDS)?;
        let arrows = self.gear("itm_arrows", 4, 0)?;
        let owner = |flags: i64, items: &[&[i64]]| Person {
            flags,
            ..person(&items.concat())
        };

        // Pieces of which only one can be worn.
        let mut owners = Vec::new();
        for count in 1..=MOST {
            for (how, flags) in [("", 0), (", guaranteed", ARMOR)] {
                owners.push((
                    format!("{count} coats{how}"),
                    owner(flags, &[&coats[..count]]),
                ));
            }
        }
        let backwards: Vec<i64> = coats[..4].iter().rev().copied().collect();
        for (how, flags) in [("", 0), (", guaranteed", ARMOR)] {
            let name = format!("4 coats, the dearest first in the list{how}");
            owners.push((name, owner(flags, &[&backwards])));
        }
        let both = owner(0, &[&hats, &coats[..2]]);
        owners.push(("2 hats and 2 coats".to_owned(), both));
        self.parade("coats", &owners, code![assign(local(0), 0);])?;

        // Weapons, of which several can be carried.
        let (one, coat) = (&swords[..1], &coats[..1]);
        let mut owners = Vec::new();
        for count in 2..=5 {
            let who = owner(ARMOR, &[&swords[..count], coat]);
            owners.push((format!("{count} swords"), who));
        }
        for count in 1..=3 {
            let more = [
                ("javelins", &javelins),
                ("spears", &spears),
                ("shields", &shields),
            ];
            for (what, items) in more {
                let who = owner(ARMOR, &[one, &items[..count], coat]);
                owners.push((format!("a sword and {count} {what}"), who));
            }
        }
        for count in 1..=4 {
            let who = owner(ARMOR | RANGED, &[&bow, &arrows[..count], one, coat]);
            owners.push((
                format!("a bow, {count} quivers and a sword, guaranteed"),
                who,
            ));
        }
        let who = owner(ARMOR | SHIELD | POLEARM, &[one, &spears, &shields, coat]);
        owners.push((
            "a sword, 3 spears and 3 shields, guaranteed".to_owned(),
            who,
        ));
        self.parade("arms", &owners, code![assign(local(0), 0);])?;

        // Weapons that are not marked as primary, and gifts of a script.
        let blunt = self.gear(SWORD, 4, 0)?[3];
        let other_bow = self.gear("itm_war_bow", 4, BOTH_HANDS)?[3];
        let other_spear = self.gear("itm_spear", 4, 0)?[3];
        let plain = [
            ("a sword not primary", ARMOR, vec![blunt]),
            (
                "a sword and a dearer one not primary",
                ARMOR,
                vec![one[0], blunt],
            ),
            (
                "a sword and a bow not primary, guaranteed",
                ARMOR | RANGED,
                vec![one[0], other_bow, arrows[0]],
            ),
            (
                "a sword and a spear not primary, guaranteed",
                ARMOR | POLEARM,
                vec![one[0], other_spear],
            ),
        ];
        let mut owners: Vec<(String, Person)> = (plain.iter())
            .map(|(name, flags, items)| ((*name).to_owned(), owner(*flags, &[items, coat])))
            .collect();
        let first = (self.shop.module.troops.len() + self.troops.len() + owners.len()) as i64;
        let gifts = [
            ("a soldier with a coat, a dearer one from a script", ARMOR),
            ("a hero with a coat, a dearer one from a script", HERO),
            (
                "a hero with a coat, a dearer one from a script, equipped",
                HERO,
            ),
            ("a soldier with 2 coats, one taken away by a script", ARMOR),
            ("a hero with 2 coats, one taken away by a script", HERO),
        ];
        for (index, (name, flags)) in gifts.into_iter().enumerate() {
            let count = if index < 3 { 1 } else { 2 };
            owners.push((name.to_owned(), owner(flags, &[&coats[..count], one])));
        }
        let who = |n: i64| tagged(TROOP, (first + n) as usize);
        let give = code![
            troop_add_item(who(0), coats[3], 0);
            troop_add_item(who(1), coats[3], 0);
            troop_add_item(who(2), coats[3], 0);
            troop_equip_items(who(2));
            troop_remove_item(who(3), coats[1]);
            troop_remove_item(who(4), coats[1]);
        ];
        self.parade("gifts", &owners, give)?;

        // What somebody holds before an enemy who only stands there.
        let agent = local(0);
        let mut enter = Block::new();
        let mut kinds = Vec::new();
        for (index, (name, flags, items)) in plain.iter().enumerate() {
            let x = 3000 + index as i64 * 3000;
            let kind = self.kind(format!("holds: {name}"));
            let troop = self.troop(&owner(*flags, &[items, coat]))?;
            enter.extend(self.enter(agent, troop, kind, 0, [x, 3000, 0]));
            let nobody = self.troop(&owner(ARMOR, &[coat]))?;
            enter.extend(self.enter(agent, nobody, 0, 1, [x, 4500, 180]));
            kinds.push(kind);
        }
        let (kind, held, left) = (local(1), local(2), local(3));
        let mut watch = code![
            try_for_agents(agent);
            agent_is_human(agent);
            agent_set_hit_points(agent, 100, 0);
            agent_slot_ge(agent, slot::KIND, 1);
            agent_get_slot(kind, agent, slot::KIND);
            agent_get_wielded_item(held, agent, 0);
            agent_get_wielded_item(left, agent, 1);
        ];
        watch.extend(say(
            self.line,
            about::EQUIPMENT,
            &[kind, held, left, 0, 0, 0, 0],
        ));
        watch.extend(code![try_end();]);
        self.missions.push(Mission {
            id: "holds",
            flags: 0,
            visitors: Vec::new(),
            player: None,
            seconds: 20,
            triggers: vec![(0.0, ONCE, enter), (1.0, ALWAYS, watch)],
        });
        Some(())
    }
}
