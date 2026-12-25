//! What a troop wears and holds, and what its face looks like.

use warhorn_data::Module;
use warhorn_formats::text::{FaceTexture, Item, Skin, Troop};
use warhorn_script::Random;
use warhorn_world::loadout;

/// The low byte of the item flags. The numbers were matched with the names of
/// the items that have them.
const KIND_MASK: i64 = 0xff;
pub(crate) const HORSE: i64 = 1;
pub(crate) const ONE_HANDED: i64 = 2;
pub(crate) const TWO_HANDED: i64 = 3;
pub(crate) const POLEARM: i64 = 4;
pub(crate) const ARROWS: i64 = 5;
pub(crate) const BOLTS: i64 = 6;
pub(crate) const SHIELD: i64 = 7;
pub(crate) const BOW: i64 = 8;
pub(crate) const CROSSBOW: i64 = 9;
pub(crate) const THROWN: i64 = 10;
const HEAD: i64 = 12;
const BODY: i64 = 13;
const LEGS: i64 = 14;
const HANDS: i64 = 15;

/// Weapons take this many places.
const PLACES: usize = loadout::ARMS;

/// Weapon flag: needs both hands.
const BOTH_HANDS: i64 = 0x20_0000;
/// Headgear flags.
const SHOWS_HAIR: i64 = 0x100_0000;
const HIDES_HEAD: i64 = 0x8000_0000;
const HIDES_BEARD: i64 = 0x10_0000_0000;

/// People can wear it where armor is out of place.
const CIVILIAN: i64 = 0x2000_0000;

/// What a place of a mission template takes away from those who appear there:
/// a bit for each of the four weapons, and one for everything else.
const NO_WEAPONS: i64 = 0xf;
const NO_HEADGEAR: i64 = 0x10;
const NO_ARMOR: i64 = 0x20;
const NO_BOOTS: i64 = 0x40;
const NO_GLOVES: i64 = 0x80;
const NO_HORSE: i64 = 0x100;
/// Helmets that hide the face.
const NO_FULL_HELM: i64 = 0x200;
const ONLY_CIVILIAN: i64 = 0x1000_0000;

/// Troop flags. The low four bits are the skin.
const SKIN_MASK: i64 = 0xf;
/// Flags of a skin that takes the shape for women of a body armor.
const SHAPE_FOR_WOMEN: i64 = 1;

/// The top bits of a mesh entry: 0 for the ordinary mesh, others for the
/// inventory, for flying ammunition and for the sheathed item.
const VARIANT_SHIFT: u32 = 60;
const INVENTORY: i64 = 1;
const FLYING: i64 = 2;
const CARRIED: i64 = 3;

/// Finds a troop by `trp_name` or `name`.
pub fn find_troop(module: &Module, name: &str) -> Option<usize> {
    let bare = |id: &str| id.to_lowercase().trim_start_matches("trp_").to_owned();
    let wanted = bare(name);
    (module.troops.iter()).position(|t| bare(&t.id) == wanted)
}

/// The first horse of the module that has a name like this, or any horse.
pub fn find_horse<'a>(module: &'a Module, name: &str) -> Option<&'a Item> {
    let mut horses = module.items.iter().filter(|item| kind(item) == HORSE);
    (horses.clone().find(|item| item.id.contains(name))).or_else(|| horses.next())
}

pub struct Outfit<'a> {
    pub skin: &'a Skin,
    pub face: Option<&'a FaceTexture>,
    pub hair: Option<Hair<'a>>,
    pub beard: Option<Hair<'a>>,
    pub shows_head: bool,
    /// Body armor has a shape for women among its frames.
    pub woman: bool,
    pub body: Option<&'a Item>,
    pub head: Option<&'a Item>,
    pub legs: Option<&'a Item>,
    pub hands: Option<&'a Item>,
    pub horse: Option<&'a Item>,
    pub right: Option<&'a Item>,
    pub left: Option<&'a Item>,
    /// Everything they fight with: up to four weapons, shields and quivers.
    pub arms: Vec<&'a Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hair<'a> {
    pub mesh: &'a str,
    pub material: Option<&'a str>,
    pub color: u32,
}

pub(crate) fn kind(item: &Item) -> i64 {
    item.flags & KIND_MASK
}

/// The mesh an item shows when it is worn or held.
pub fn mesh(item: &Item) -> Option<&str> {
    (item.meshes.iter())
        .find(|(_, bits)| bits >> VARIANT_SHIFT == 0)
        .or(item.meshes.first())
        .map(|(mesh, _)| mesh.as_str())
}

/// The mesh of an item that lies on the ground: that of the inventory, see
/// section 1 of `docs/specs/items.md`.
pub fn lying_mesh(item: &Item) -> Option<&str> {
    let lying = (item.meshes.iter()).find(|(_, bits)| bits >> VARIANT_SHIFT == INVENTORY);
    lying.map(|(mesh, _)| mesh.as_str()).or_else(|| mesh(item))
}

/// The mesh of ammunition or of a thrown weapon in the air.
pub fn flying_mesh(item: &Item) -> Option<&str> {
    let flying = (item.meshes.iter()).find(|(_, bits)| bits >> VARIANT_SHIFT == FLYING);
    flying.map(|(mesh, _)| mesh.as_str()).or_else(|| mesh(item))
}

/// The mesh of an item that is carried and not held, such as a sword in its
/// scabbard or a quiver.
pub fn carried_mesh(item: &Item) -> Option<&str> {
    let carried = (item.meshes.iter()).find(|(_, bits)| bits >> VARIANT_SHIFT == CARRIED);
    carried
        .map(|(mesh, _)| mesh.as_str())
        .or_else(|| mesh(item))
}

/// Six bits of the first word of a face code.
fn face_field(code: i64, index: u32) -> usize {
    ((code >> (index * 6)) & 0x3f) as usize
}

/// A color between the ones a face allows.
fn hair_color(colors: &[i64], position: f32) -> u32 {
    let at = position * colors.len().saturating_sub(1) as f32;
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    let (Some(from), Some(to)) = (colors.get(low), colors.get(high)) else {
        return u32::MAX;
    };
    let (from, to) = ((*from as u32).to_le_bytes(), (*to as u32).to_le_bytes());
    u32::from_le_bytes(std::array::from_fn(|i| {
        let (a, b) = (f32::from(from[i]), f32::from(to[i]));
        (a + (b - a) * at.fract()).round() as u8
    }))
}

/// The items that make an outfit.
#[derive(Debug, Clone, Default)]
struct Kit<'a> {
    head: Option<&'a Item>,
    body: Option<&'a Item>,
    legs: Option<&'a Item>,
    hands: Option<&'a Item>,
    horse: Option<&'a Item>,
    arms: Vec<&'a Item>,
}

impl<'a> Kit<'a> {
    fn place(&mut self, kind: i64) -> Option<&mut Option<&'a Item>> {
        Some(match kind {
            HEAD => &mut self.head,
            BODY => &mut self.body,
            LEGS => &mut self.legs,
            HANDS => &mut self.hands,
            HORSE => &mut self.horse,
            _ => return None,
        })
    }

    /// Dresses for a place of a mission template. `wardrobe` is everything
    /// that the troop has, and `gifts` are the things that lie ready there.
    fn change(&mut self, flags: i64, wardrobe: &[&'a Item], gifts: &[&'a Item]) {
        if flags & ONLY_CIVILIAN != 0 {
            for part in [HEAD, BODY, LEGS, HANDS] {
                let Some(place) = self.place(part) else {
                    continue;
                };
                if place.is_none_or(|i| i.flags & CIVILIAN != 0) {
                    continue;
                }
                let fits = |i: &&&Item| kind(i) == part && i.flags & CIVILIAN != 0;
                let other = wardrobe.iter().find(fits).copied();
                // Better in armor than in nothing.
                *place = match part {
                    BODY | LEGS => other.or(*place),
                    _ => other,
                };
            }
        }
        for (flag, part) in [
            (NO_HEADGEAR, HEAD),
            (NO_ARMOR, BODY),
            (NO_BOOTS, LEGS),
            (NO_GLOVES, HANDS),
            (NO_HORSE, HORSE),
        ] {
            if flags & flag != 0
                && let Some(place) = self.place(part)
            {
                *place = None;
            }
        }
        if flags & NO_FULL_HELM != 0 {
            self.head = self.head.filter(|h| h.flags & HIDES_HEAD == 0);
        }
        let mut number = 0;
        self.arms.retain(|_| {
            number += 1;
            flags & NO_WEAPONS & (1 << (number - 1)) == 0
        });
        for &gift in gifts {
            if let Some(place) = self.place(kind(gift)) {
                place.get_or_insert(gift);
            } else if self.arms.len() < PLACES {
                self.arms.push(gift);
            }
        }
    }
}

impl<'a> Outfit<'a> {
    /// What someone of the campaign wears in a mission. Soldiers and most heroes
    /// are dressed out of what they own now, with gifts and losses by scripts.
    /// `chosen` is true for the player and the companions, who wear what the
    /// player gave them: [`warhorn_world::World::player_dresses`].
    pub fn worn(
        module: &'a Module,
        troop: &Troop,
        person: &warhorn_world::Troop,
        chosen: bool,
        seed: u32,
        flags: i64,
        gifts: &[i64],
    ) -> Option<Self> {
        let item = |id: i64| module.items.get(usize::try_from(id).ok()?);
        // Merchants do not wear what they sell.
        let (mut kit, wardrobe) = if chosen || person.is_merchant() {
            Kit::equipped(module, troop, person, seed)
        } else {
            let owned: Vec<&Item> = person.owned().filter_map(item).collect();
            (Kit::draw(&owned, person.flags, seed), owned)
        };
        let gifts: Vec<&Item> = gifts.iter().filter_map(|id| item(*id)).collect();
        kit.change(flags, &wardrobe, &gifts);
        let weapon = first_weapon(&kit.arms);

        let shield = kit.arms.iter().copied().find(|i| kind(i) == SHIELD);
        Self::of(
            module,
            troop.face_keys[0],
            person.flags,
            kit,
            weapon,
            shield,
        )
    }

    /// What a soldier of this kind may wear. The same seed gives the same
    /// result. `None` if the module has no skins.
    pub fn choose(module: &'a Module, troop: &Troop, seed: u32) -> Option<Self> {
        let (kit, weapon, shield) = Kit::choose(module, troop, seed);
        Self::of(module, troop.face_keys[0], troop.flags, kit, weapon, shield)
    }
}

impl<'a> Kit<'a> {
    /// What is in the equipment of someone whom the player or nobody dresses,
    /// or else something out of the record of the troop. Also returns all that
    /// can be changed into.
    fn equipped(
        module: &'a Module,
        troop: &Troop,
        person: &warhorn_world::Troop,
        seed: u32,
    ) -> (Self, Vec<&'a Item>) {
        let item = |id: i64| module.items.get(usize::try_from(id).ok()?);
        let owned: Vec<Option<&Item>> = (person.equipment.iter())
            .map(|slot| item(slot.as_ref()?.item))
            .collect();
        let mut wardrobe: Vec<&Item> = owned.iter().flatten().copied().collect();
        let bag = person.bag.iter().flatten();
        wardrobe.extend(bag.filter_map(|slot| item(slot.item)));
        wardrobe.extend(troop.inventory.iter().filter_map(|[id, _]| item(*id)));
        let has_own = person.is_hero() && owned.iter().any(Option::is_some);
        let kit = if has_own || troop.inventory.iter().all(|[id, _]| *id < 0) {
            let mut kit = Self::default();
            for item in owned.into_iter().flatten() {
                if let Some(place) = kit.place(kind(item)) {
                    *place = Some(item);
                } else if kit.arms.len() < PLACES {
                    kit.arms.push(item);
                }
            }
            kit
        } else {
            Self::choose(module, troop, seed).0
        };
        (kit, wardrobe)
    }

    /// Draws out of the record of a troop, as [`Self::draw`] does. Also returns
    /// the weapon and the shield to hold first: those of the earliest places.
    fn choose(
        module: &'a Module,
        troop: &Troop,
        seed: u32,
    ) -> (Self, Option<&'a Item>, Option<&'a Item>) {
        let owned: Vec<&Item> = (troop.inventory.iter())
            .filter_map(|[item, _]| module.items.get(usize::try_from(*item).ok()?))
            .collect();
        let kit = Self::draw(&owned, troop.flags, seed);
        let weapon = first_weapon(&kit.arms);
        let shield = kit.arms.iter().copied().find(|i| kind(i) == SHIELD);
        (kit, weapon, shield)
    }

    /// Draws what a soldier takes of these things, by the rules that the
    /// campaign has for it. The same seed gives the same result.
    fn draw(owned: &[&'a Item], flags: i64, seed: u32) -> Self {
        let taken = loadout::draw(owned, flags, &mut Random::new(u64::from(seed)));
        let item = |at: Option<usize>| at.map(|at| owned[at]);
        Self {
            head: item(taken.head),
            body: item(taken.body),
            legs: item(taken.legs),
            hands: item(taken.hands),
            horse: item(taken.horse),
            arms: taken.arms.iter().map(|&at| owned[at]).collect(),
        }
    }
}

/// The weapon of the earliest place.
fn first_weapon<'a>(arms: &[&'a Item]) -> Option<&'a Item> {
    let weapons = [ONE_HANDED, TWO_HANDED, POLEARM, BOW, CROSSBOW, THROWN];
    arms.iter().copied().find(|i| weapons.contains(&kind(i)))
}
impl<'a> Outfit<'a> {
    fn of(
        module: &'a Module,
        face_code: i64,
        flags: i64,
        kit: Kit<'a>,
        weapon: Option<&'a Item>,
        shield: Option<&'a Item>,
    ) -> Option<Self> {
        let skin =
            (module.skins.get((flags & SKIN_MASK) as usize)).or_else(|| module.skins.first())?;
        let Kit {
            head,
            body,
            legs,
            hands,
            horse,
            arms,
        } = kit;
        // A bow is held in the left hand and drawn with the right one.
        let (right, left) = match weapon {
            Some(bow) if kind(bow) == BOW => (None, Some(bow)),
            Some(weapon) if weapon.flags & BOTH_HANDS != 0 => (Some(weapon), None),
            weapon => (weapon, shield),
        };

        let code = face_code;
        let face = (skin.faces.get(face_field(code, 2))).or_else(|| skin.faces.first());
        let color = face.map_or(u32::MAX, |f| {
            hair_color(&f.hair_colors, face_field(code, 4) as f32 / 63.0)
        });
        // Number 0 means none.
        let hair_mesh = |meshes: &'a [String], number: usize, material: Option<&'a String>| {
            Some(Hair {
                mesh: meshes.get(number.checked_sub(1)?)?,
                material: material.map(String::as_str),
                color,
            })
        };
        let headgear = head.map_or(0, |h| h.flags);
        let shows_head = headgear & HIDES_HEAD == 0;
        let shows_hair = shows_head && (head.is_none() || headgear & SHOWS_HAIR != 0);
        let shows_beard = shows_head && headgear & HIDES_BEARD == 0;
        let hair_material = face.and_then(|f| f.hair_materials.first());
        Some(Self {
            skin,
            face,
            hair: hair_mesh(&skin.hair_meshes, face_field(code, 0), hair_material)
                .filter(|_| shows_hair),
            beard: hair_mesh(&skin.beard_meshes, face_field(code, 1), hair_material)
                .filter(|_| shows_beard),
            shows_head,
            // The flags of the skin say which shape, not its place in the list.
            woman: skin.flags == SHAPE_FOR_WOMEN,
            body,
            head,
            legs,
            hands,
            horse,
            right,
            left,
            arms,
        })
    }

    /// The action to show when none was asked for.
    pub fn idle_action(&self) -> &'static str {
        if self.horse.is_some() {
            return "ride_0";
        }
        match self.right.map(kind) {
            Some(ONE_HANDED) => "stand_single",
            Some(CROSSBOW) => "stand_crossbow",
            Some(TWO_HANDED) => "stand_greatsword",
            Some(POLEARM) if self.left.is_none() => "stand_staff",
            _ => "stand_man",
        }
    }

    /// Puts the weapons away, as people do in towns.
    pub fn disarm(&mut self) {
        (self.right, self.left) = (None, None);
    }

    /// Puts them away and keeps the shield, whose arms are painted.
    pub fn put_away(&mut self) {
        self.right = None;
        self.left = self.arms.iter().copied().find(|i| kind(i) == SHIELD);
    }

    /// Everything that was picked, for printing.
    pub fn items(&self) -> impl Iterator<Item = &'a Item> {
        [
            self.head, self.body, self.legs, self.hands, self.right, self.left, self.horse,
        ]
        .into_iter()
        .flatten()
    }
}

/// What the horse does while its rider plays an action, and the other way
/// round. `ride_0` to `ride_4` have the same steps as the paces of the horse.
pub fn counterpart(action: &str) -> &'static str {
    match action {
        "ride_1" | "lancer_ride_1" => "horse_pace_1",
        "ride_2" => "horse_pace_2",
        "ride_3" => "horse_pace_3",
        "ride_4" | "lancer_ride_4" | "lancer_ride_4_no_shield" => "horse_pace_4",
        "ride_rear" => "horse_rear",
        "ride_jump" => "horse_jump",
        "ride_jump_end" => "horse_jump_end",
        "ride_turn_right" => "horse_turn_right",
        "ride_turn_left" => "horse_turn_left",
        "horse_pace_1" | "horse_slow" | "horse_walk_backward" => "ride_1",
        "horse_pace_2" => "ride_2",
        "horse_pace_3" => "ride_3",
        "horse_pace_4" => "ride_4",
        "horse_rear" => "ride_rear",
        "horse_jump" => "ride_jump",
        "horse_jump_end" => "ride_jump_end",
        "horse_turn_right" => "ride_turn_right",
        "horse_turn_left" => "ride_turn_left",
        other if other.starts_with("horse_") => "ride_0",
        _ => "horse_stand",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, flags: i64) -> Item {
        Item {
            id: id.into(),
            name: String::new(),
            plural: String::new(),
            meshes: vec![
                (format!("{id}_carry"), 3 << VARIANT_SHIFT),
                (id.to_owned(), 0),
            ],
            flags,
            capabilities: 0,
            value: 0,
            modifiers: 0,
            weight: 0.0,
            abundance: 0,
            stats: [0; 11],
            factions: Vec::new(),
            triggers: Vec::new(),
        }
    }

    fn module(items: Vec<Item>) -> Module {
        let face = FaceTexture {
            material: "face".into(),
            color: 0xffff_ffff,
            hair_materials: vec!["hair".into()],
            hair_colors: vec![0xff00_0000, 0xffff_ffff],
        };
        let skin = Skin {
            name: "man".into(),
            flags: 0,
            body: "man_body".into(),
            calf: "man_calf_l".into(),
            hand: "m_handL".into(),
            head: "male_head".into(),
            face_keys: Vec::new(),
            hair_meshes: vec!["short".into(), "long".into()],
            beard_meshes: vec!["beard".into()],
            hair_materials: Vec::new(),
            beard_materials: Vec::new(),
            faces: vec![face],
            voices: Vec::new(),
            skeleton: "skel_human".into(),
            scale: 1.0,
            particle_systems: [0; 2],
            constraints: Vec::new(),
        };
        Module {
            items,
            skins: vec![skin],
            ..Default::default()
        }
    }

    fn troop(flags: i64, count: i64) -> Troop {
        Troop {
            id: String::new(),
            name: String::new(),
            plural: String::new(),
            image: String::new(),
            flags,
            scene: 0,
            reserved: 0,
            faction: 0,
            upgrades: [0; 2],
            inventory: (0..count).map(|i| [i, 0]).chain([[-1, 0]]).collect(),
            attributes: [0; 5],
            proficiencies: [0; 7],
            skills: [0; 6],
            // Hair 2, beard 1, hair color in the middle.
            face_keys: [2 | 1 << 6 | 63 << 24, 0, 0, 0, 0, 0, 0, 0],
        }
    }

    const HERO: i64 = 0x10;
    const GUARANTEE_HORSE: i64 = 0x100_0000;
    const GUARANTEE_SHIELD: i64 = 0x200_0000;
    const RANGED: i64 = 0x400_0000;
    const GUARANTEE_HELMET: i64 = 0x40_0000;
    const GUARANTEE_POLEARM: i64 = 0x800_0000;

    fn held(module: &Module, flags: i64) -> (Option<&str>, Option<&str>) {
        let troop = troop(flags, module.items.len() as i64);
        let outfit = Outfit::choose(module, &troop, 1).unwrap();
        (outfit.right.and_then(mesh), outfit.left.and_then(mesh))
    }

    #[test]
    fn shields_go_with_one_handed_weapons_only() {
        let sword = module(vec![item("sword", ONE_HANDED), item("shield", SHIELD)]);
        assert_eq!(
            held(&sword, GUARANTEE_SHIELD),
            (Some("sword"), Some("shield"))
        );
        let axe = module(vec![
            item("axe", TWO_HANDED | BOTH_HANDS),
            item("shield", SHIELD),
        ]);
        assert_eq!(held(&axe, GUARANTEE_SHIELD), (Some("axe"), None));
    }

    #[test]
    fn archers_hold_the_bow_in_the_left_hand() {
        let items = module(vec![item("sword", ONE_HANDED), item("bow", BOW)]);
        assert_eq!(held(&items, RANGED), (None, Some("bow")));
        assert_eq!(held(&items, 0), (Some("sword"), None));
    }

    #[test]
    fn riders_hold_their_polearms() {
        let items = module(vec![
            item("sword", ONE_HANDED),
            item("lance", POLEARM),
            item("horse", HORSE),
        ]);
        let knight = GUARANTEE_HORSE | GUARANTEE_POLEARM;
        assert_eq!(held(&items, knight), (Some("lance"), None));
    }

    #[test]
    fn headgear_hides_what_it_covers() {
        let look = |flags: Option<i64>| {
            let items = module(flags.map(|f| item("hat", HEAD | f)).into_iter().collect());
            let outfit = Outfit::choose(
                &items,
                &troop(GUARANTEE_HELMET, items.items.len() as i64),
                1,
            )
            .unwrap();
            (
                outfit.shows_head,
                outfit.hair.is_some(),
                outfit.beard.is_some(),
            )
        };
        assert_eq!(look(None), (true, true, true));
        assert_eq!(look(Some(0)), (true, false, true));
        assert_eq!(look(Some(SHOWS_HAIR)), (true, true, true));
        assert_eq!(look(Some(HIDES_BEARD)), (true, false, false));
        assert_eq!(look(Some(HIDES_HEAD)), (false, false, false));
    }

    #[test]
    fn people_wear_what_their_troop_owns_now() {
        const ARMORED: i64 = 0x20_0000;
        let mut coats = module(vec![item("rags", BODY), item("mail", BODY)]);
        coats.items[1].value = 10;
        let slot = |item| {
            Some(warhorn_world::Slot {
                item,
                modifier: 0,
                amount: 0,
            })
        };
        let body = |person: &warhorn_world::Troop, record: &Troop, chosen| {
            let outfit = Outfit::worn(&coats, record, person, chosen, 1, 0, &[]).unwrap();
            outfit.body.and_then(mesh).map(str::to_owned)
        };

        // A hero who got a dearer coat wears it at once, a companion only when
        // the player puts it on.
        let record = troop(HERO, 1);
        let mut person = warhorn_world::Troop::new(&record, &coats);
        person.bag.push(slot(1));
        assert_eq!(body(&person, &record, false).as_deref(), Some("mail"));
        assert_eq!(body(&person, &record, true).as_deref(), Some("rags"));

        // A soldier has what is left after scripts have given and taken.
        let record = troop(ARMORED, 1);
        let mut person = warhorn_world::Troop::new(&record, &coats);
        assert_eq!(body(&person, &record, false).as_deref(), Some("rags"));
        person.bag = vec![slot(1)];
        assert_eq!(body(&person, &record, false).as_deref(), Some("mail"));
        person.bag.clear();
        assert_eq!(body(&person, &record, false), None);
    }
    #[test]
    fn the_flags_of_a_skin_say_whether_armor_takes_the_shape_for_women() {
        let mut items = module(Vec::new());
        // Another skin of a man, one of a woman, and one more with her shape.
        for flags in [0, 1, 1] {
            let mut skin = items.skins[0].clone();
            skin.flags = flags;
            items.skins.push(skin);
        }
        let woman = |skin| Outfit::choose(&items, &troop(skin, 0), 1).unwrap().woman;
        assert_eq!([0, 1, 2, 3].map(woman), [false, false, true, true]);
        assert!(woman(HERO | 2));
    }

    #[test]
    fn face_code_picks_hair_and_color() {
        let items = module(Vec::new());
        let outfit = Outfit::choose(&items, &troop(0, 0), 1).unwrap();
        let hair = outfit.hair.unwrap();
        assert_eq!((hair.mesh, hair.color), ("long", 0xffff_ffff));
        assert_eq!(hair_color(&[0xff00_0000, 0xff64_6464], 0.5), 0xff32_3232);
        assert_eq!(hair_color(&[], 0.5), u32::MAX);
    }
}
