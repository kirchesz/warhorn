//! Characters and horses in the world.

use bevy::ecs::system::SystemParam;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::prelude::*;
use warhorn_data::Module;
use warhorn_formats::text::Item;
use warhorn_render::detail::Levels;
use warhorn_render::pose::Clip;
use warhorn_render::rig::{self, Animator, Rigs};
use warhorn_render::tableau::{Layer, Painting};
use warhorn_render::{Form, Library, to_bevy_vec};
use warhorn_script::Machine;
use warhorn_world::{NOBODY, World, tableaux};

use crate::outfit::{self, ARROWS, BOLTS, BOW, CROSSBOW, Hair, Outfit, SHIELD, THROWN, kind};
use crate::{carry, fittings};

/// The flag of an item whose scabbard or case stays while it is in the hand.
const SHOW_HOLSTER: i64 = 0x8_0000_0000;
/// The time of a body armor that has the shape for women, of a shield on the
/// arm and of a scabbard without its weapon: `docs/specs/resources.md`,
/// section 3.
const WOMAN: i32 = 10;
const ON_ARM: i32 = 300;
const DRAWN: i32 = 10;
/// How many steps the string of a bow has from rest to fully drawn.
pub const DRAW_STEPS: u8 = 8;

/// The shapes that the parts of a thing take: for each shape, the levels of
/// detail of each part.
pub struct Shapes {
    meshes: Vec<Vec<Vec<Handle<Mesh>>>>,
}

impl Shapes {
    pub fn count(&self) -> usize {
        self.meshes.len()
    }

    /// Gives the parts the shape with this number. `false` if a part is not
    /// there yet.
    pub fn apply(
        &self,
        number: usize,
        parts: &[Entity],
        meshes: &mut Query<(&mut Mesh3d, Option<&mut Levels>)>,
    ) -> bool {
        let Some(shape) = self.meshes.get(number) else {
            return true;
        };
        let mut all = true;
        for (&part, levels) in parts.iter().zip(shape) {
            let Ok((mut mesh, current)) = meshes.get_mut(part) else {
                all = false;
                continue;
            };
            let next = match current {
                Some(mut current) => current.change(levels.clone()),
                None => levels.first().cloned(),
            };
            if let Some(next) = next {
                mesh.0 = next;
            }
        }
        all
    }
}

/// An item that hangs on a body while it is not in use.
pub struct Hung {
    pub parts: Vec<Entity>,
    /// Its scabbard or case stays while it is in the hand.
    pub holster: bool,
    /// Arrows and the like, of which there are fewer and fewer.
    pub empties: Option<Shapes>,
    /// Without the weapon, if the holster has such a shape.
    pub drawn: Option<Shapes>,
}

/// Item flags: the mesh carries bone weights.
const ATTACH_MASK: i64 = 0xf00;
const ATTACH_SKELETON: i64 = 0xf00;
/// The material of bare skin. It takes its color from the face.
const SKIN: &str = "skin";
/// The frame of a hand mesh that holds something.
const FIST: Form = Form::Frame(1);
const HORSE_SKELETON: &str = "skel_horse";
/// The bones that hold things.
const LEFT: &str = "item.L";
const RIGHT: &str = "item.R";
/// Shields are modeled around the forearm: their middle is where the fist is.
const SHIELD_ARM: &str = "forearm.L";

/// Everything it takes to spawn a character.
#[derive(SystemParam)]
pub struct AgentSpawner<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub library: ResMut<'w, Library>,
    rigs: ResMut<'w, Rigs>,
    bindposes: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub images: ResMut<'w, Assets<Image>>,
    pub materials: ResMut<'w, Assets<StandardMaterial>>,
}

/// The entities of one character. The rider and the horse each have an
/// [`Animator`].
#[derive(Debug, Clone)]
pub struct Agent {
    pub root: Entity,
    pub body: Entity,
    /// The meshes of the body armor.
    pub torso: Vec<Entity>,
    /// The meshes of what is in the left hand.
    pub left: Vec<Entity>,
    pub horse: Option<Entity>,
}

/// The bones that hold what is in the hands, to give someone new arms.
#[derive(Debug, Clone, Copy)]
pub struct Holders {
    left: Entity,
    right: Entity,
    shield: Entity,
    /// Where things hang.
    abdomen: Option<Entity>,
    thorax: Option<Entity>,
    thigh: Option<Entity>,
}

impl Holders {
    /// Where the right hand, the left hand and the shield are now.
    pub(crate) fn places(&self, globals: &Query<&GlobalTransform>) -> Option<[Vec3; 3]> {
        let place = |bone| Some(globals.get(bone).ok()?.translation());
        Some([place(self.right)?, place(self.left)?, place(self.shield)?])
    }

    fn hanging(&self, bone: &str) -> Option<Entity> {
        match bone {
            "abdomen" => self.abdomen,
            "thorax" => self.thorax,
            _ => self.thigh,
        }
    }
}

/// The bone that an item in use is fixed to.
fn holder(item: &Item) -> &'static str {
    match kind(item) {
        SHIELD => SHIELD_ARM,
        BOW => LEFT,
        _ => RIGHT,
    }
}

/// Finds the animations of an action, one for each of its variants.
pub fn clips(module: &Module, library: &Library, action: &str) -> Result<Vec<Clip>, String> {
    let found = (module.actions.iter())
        .find(|a| a.name.eq_ignore_ascii_case(action))
        .ok_or_else(|| format!("{} has no action {action:?}", module.name))?;
    (found.sequences.iter())
        .map(|sequence| {
            let animation = library.data.animation(&sequence.animation);
            let animation =
                animation.ok_or_else(|| format!("there is no animation {}", sequence.animation))?;
            Ok(Clip::new(sequence, animation))
        })
        .collect()
}

/// What is to be painted, and the material it belongs to.
pub fn painting<'m>(
    module: &'m Module,
    picture: &tableaux::Painting,
) -> Option<(&'m str, Painting)> {
    let tableau = (module.tableaux).get(usize::try_from(picture.tableau).ok()?)?;
    let side = |index: usize| tableau.values[index].clamp(1, 2048) as u32;
    let painting = Painting {
        size: [side(0), side(1)],
        view: picture.view,
        background: picture.background,
        layers: (picture.layers.iter())
            .filter_map(|layer| flat(module, layer))
            .collect(),
    };
    Some((&tableau.material, painting))
}

/// Finds the mesh of a layer. Meshes in `meshes.txt` have a place of their
/// own, which comes first.
pub fn flat(module: &Module, layer: &tableaux::Layer) -> Option<Layer> {
    let mesh = module
        .mesh_resources
        .get(usize::try_from(layer.mesh).ok()?)?;
    let [x, y, z, pitch, roll, yaw, width, depth, height] = mesh.transform;
    let turn = Quat::from_rotation_z(yaw.to_radians())
        * Quat::from_rotation_x(pitch.to_radians())
        * Quat::from_rotation_y(roll.to_radians());
    let own = Mat4::from_scale_rotation_translation(
        Vec3::new(width, depth, height),
        turn,
        Vec3::new(x, y, z),
    );
    let [side, front, up] = layer.position.axes.map(Vec3::from);
    let scale = Vec3::from(layer.position.scale) * layer.scale;
    let place = Mat4::from_cols(
        side.extend(0.0),
        front.extend(0.0),
        up.extend(0.0),
        Vec3::from(layer.position.origin).extend(1.0),
    );
    Some(Layer {
        mesh: mesh.mesh.clone(),
        place: place * Mat4::from_scale(scale) * own,
        color: layer.color,
    })
}

/// A skeleton that is being dressed.
struct Doll {
    entity: Entity,
    animator: Animator,
    bones: Vec<String>,
    /// Tint of bare skin.
    skin: u32,
}

impl Doll {
    fn bone(&self, name: &str) -> usize {
        // Every human skeleton has the bones that are asked for.
        self.bones.iter().position(|b| b == name).unwrap_or(0)
    }
}

impl AgentSpawner<'_, '_> {
    /// Spawns a character in the place of `transform`, on its horse if it has
    /// one.
    pub fn spawn(&mut self, outfit: &Outfit, transform: Transform) -> Result<Agent, String> {
        let (root, doll) = self.character(outfit, transform)?;
        let form = |item: Option<&Item>| if item.is_some() { FIST } else { Form::Plain };
        let torso = self.dress(&doll, outfit, [form(outfit.left), form(outfit.right)]);
        let [left, _] = [outfit.left, outfit.right].map(|item| {
            let (item, mesh) = (item?, item.and_then(outfit::mesh)?);
            let form = if kind(item) == SHIELD {
                Form::At(ON_ARM)
            } else {
                Form::Plain
            };
            Some(self.fix(&doll, mesh, holder(item), form, None))
        });
        let body = doll.entity;
        self.commands.entity(body).insert(doll.animator);

        let horse = match outfit.horse.and_then(outfit::mesh) {
            Some(mesh) => Some(self.horse(mesh, root)?),
            None => None,
        };
        Ok(Agent {
            root,
            body,
            torso,
            left: left.unwrap_or_default(),
            horse,
        })
    }

    /// Spawns someone who has put the arms away: nothing is in the hands, and
    /// what can be carried hangs at the belt and on the back.
    pub fn spawn_at_ease(
        &mut self,
        outfit: &Outfit,
        transform: Transform,
    ) -> Result<Agent, String> {
        let (root, doll) = self.character(outfit, transform)?;
        // Pictures of the original show fists, although nothing is in them.
        let torso = self.dress(&doll, outfit, [FIST; 2]);
        let holders = self.holders(&doll);
        let mut left = Vec::new();
        for item in &outfit.arms {
            if let Some(hung) = self.hang(item, &holders)
                && kind(item) == SHIELD
            {
                left = hung.parts;
            }
        }
        let horse = match outfit.horse.and_then(outfit::mesh) {
            Some(mesh) => Some(self.horse(mesh, root)?),
            None => None,
        };
        let body = doll.entity;
        self.commands.entity(body).insert(doll.animator);
        Ok(Agent {
            root,
            body,
            torso,
            left,
            horse,
        })
    }

    fn holders(&self, doll: &Doll) -> Holders {
        let [left, right, shield] =
            [LEFT, RIGHT, SHIELD_ARM].map(|bone| doll.animator.joints[doll.bone(bone)]);
        let [abdomen, thorax, thigh] = ["abdomen", "thorax", "thigh.R"].map(|name| {
            (doll.bones.iter().position(|b| b == name)).map(|bone| doll.animator.joints[bone])
        });
        Holders {
            left,
            right,
            shield,
            abdomen,
            thorax,
            thigh,
        }
    }

    /// Spawns a fighter without the horse. Also returns the meshes of each of
    /// the arms, which are hidden until they are in the hands.
    pub fn spawn_armed(
        &mut self,
        module: &Module,
        outfit: &Outfit,
        transform: Transform,
    ) -> Result<(Agent, Vec<Vec<Entity>>, Holders), String> {
        let (root, doll) = self.character(outfit, transform)?;
        let torso = self.dress(&doll, outfit, [FIST; 2]);
        let holders = self.holders(&doll);
        let arms = (outfit.arms.iter())
            .map(|item| self.arm(module, item, &holders))
            .collect();
        let body = doll.entity;
        self.commands.entity(body).insert(doll.animator);
        let agent = Agent {
            root,
            body,
            torso,
            left: Vec::new(),
            horse: None,
        };
        Ok((agent, arms, holders))
    }

    /// Gives an item to a fighter. Its meshes are hidden until it is in the
    /// hands.
    pub fn arm(&mut self, module: &Module, item: &Item, holders: &Holders) -> Vec<Entity> {
        let Some(mesh) = outfit::mesh(item) else {
            return Vec::new();
        };
        let bone = match holder(item) {
            LEFT => holders.left,
            SHIELD_ARM => holders.shield,
            _ => holders.right,
        };
        let form = if kind(item) == SHIELD {
            Form::At(ON_ARM)
        } else {
            Form::Plain
        };
        let parts: Vec<Entity> = (self.parts(u32::MAX, mesh, form, None).into_iter())
            .map(|part| rig::fix(&mut self.commands, part, bone))
            .collect();
        self.simplify(mesh, form, &parts);
        for part in &parts {
            self.commands.entity(*part).insert(Visibility::Hidden);
        }
        if let Some(first) = parts.first() {
            self.burn(module, item, *first);
        }
        parts
    }

    /// Adds a mesh to an item that someone carries, such as the flag of a
    /// lance. It is shown and hidden with the item. Meshes that bend with a
    /// body cannot be added this way.
    pub fn arm_with(&mut self, mesh: &str, item: &Item, holders: &Holders) -> Vec<Entity> {
        let bone = match holder(item) {
            LEFT => holders.left,
            SHIELD_ARM => holders.shield,
            _ => holders.right,
        };
        let parts: Vec<Entity> = (self.parts(u32::MAX, mesh, Form::Plain, None).into_iter())
            .map(|part| rig::fix(&mut self.commands, part, bone))
            .collect();
        for part in &parts {
            self.commands.entity(*part).insert(Visibility::Hidden);
        }
        parts
    }

    /// The shapes of a bow or a crossbow from rest to fully drawn, if it has
    /// any.
    pub fn strings(&mut self, item: &Item) -> Option<Shapes> {
        let mesh = outfit::mesh(item)?;
        let shoots = matches!(kind(item), BOW | CROSSBOW);
        (shoots && self.last_time(mesh) >= 100).then(|| {
            let step = |n: u8| i32::from(n) * 100 / i32::from(DRAW_STEPS);
            self.shapes(mesh, (0..=DRAW_STEPS).map(step))
        })
    }

    /// Hangs an item on the belt or the back, if it has a way to be carried.
    pub fn hang(&mut self, item: &Item, holders: &Holders) -> Option<Hung> {
        let (hook, mesh) = (carry::hook(item)?, outfit::carried_mesh(item)?);
        let bone = holders.hanging(hook.bone)?;
        let parts: Vec<Entity> = (self.parts(u32::MAX, mesh, Form::Plain, None).into_iter())
            .map(|part| rig::fix(&mut self.commands, part, bone))
            .collect();
        self.simplify(mesh, Form::Plain, &parts);
        let offset = Transform::from_matrix(hook.place(carry::length(item)));
        for part in &parts {
            // After the turn that every mesh on a bone has.
            self.commands
                .entity(*part)
                .entry::<Transform>()
                .and_modify(move |mut place| *place = offset * *place);
        }
        let holster = item.capabilities & SHOW_HOLSTER != 0;
        let last = self.last_time(mesh);
        // Frames from 10 on in steps of 10, from empty to full.
        let empties = matches!(kind(item), ARROWS | BOLTS | THROWN) && last > DRAWN;
        let empties = empties.then(|| self.shapes(mesh, (1..=last / 10).map(|n| n * 10)));
        let drawn = holster && empties.is_none() && last >= DRAWN;
        let drawn = drawn.then(|| self.shapes(mesh, [0, DRAWN].into_iter()));
        Some(Hung {
            parts,
            holster,
            empties,
            drawn,
        })
    }

    /// The last time of the vertex animation of a model.
    fn last_time(&self, mesh: &str) -> i32 {
        let parts = self.library.data.model(mesh, 0);
        let times = parts.iter().flat_map(|p| &p.frames).map(|f| f.time);
        times.max().unwrap_or(0)
    }

    fn shapes(&mut self, mesh: &str, times: impl Iterator<Item = i32>) -> Shapes {
        let (images, materials) = (&mut *self.images, &mut *self.materials);
        let meshes = times
            .map(|time| {
                let form = Form::At(time);
                (self.library).levels(mesh, form, &mut self.meshes, images, materials)
            })
            .collect();
        Shapes { meshes }
    }

    /// Puts the arms that a troop carries on its shield and armor, when it is
    /// not in a scene.
    pub fn emblazon(
        &mut self,
        machine: &mut Machine<World>,
        outfit: &Outfit,
        agent: &Agent,
        troop: i64,
    ) {
        let module = machine.host.module.clone();
        for (item, parts) in [(outfit.body, &agent.torso), (outfit.left, &agent.left)] {
            let picture = item.and_then(|i| tableaux::heraldry(machine, i, NOBODY, troop));
            if let Some(picture) = picture {
                self.adorn(&module, parts, &picture);
            }
        }
    }

    /// Puts a picture on the meshes of an item, such as the arms of a lord on a
    /// shield.
    pub fn adorn(&mut self, module: &Module, parts: &[Entity], painting: &tableaux::Painting) {
        let Some((material, painting)) = self::painting(module, painting) else {
            return;
        };
        let (images, materials) = (&mut *self.images, &mut *self.materials);
        let library = &mut self.library;
        let material = library.painted(material, &painting, images, materials);
        for part in parts {
            let mut part = self.commands.entity(*part);
            part.insert(MeshMaterial3d(material.clone()));
        }
    }

    /// Adds the fire of a torch and the light of it.
    fn burn(&mut self, module: &Module, item: &Item, parent: Entity) {
        let event = fittings::ITEM_INIT;
        let fittings = fittings::from_triggers(&item.triggers, event, 1.0, true);
        let commands = &mut self.commands;
        for emitter in &fittings.emitters {
            if let Some(new) = crate::emitting(module, emitter) {
                let place = Transform::from_translation(to_bevy_vec(emitter.offset));
                commands.spawn((new, place, Visibility::Inherited, ChildOf(parent)));
            }
        }
        let light = fittings.light.as_ref();
        if let Some(light) = light.and_then(|l| crate::point_light(l, Transform::IDENTITY)) {
            commands.spawn((light, ChildOf(parent)));
        }
    }

    fn character(
        &mut self,
        outfit: &Outfit,
        transform: Transform,
    ) -> Result<(Entity, Doll), String> {
        let root = self.commands.spawn((transform, Visibility::default())).id();
        let mut doll = self.doll(&outfit.skin.skeleton, root)?;
        doll.skin = outfit.face.map_or(u32::MAX, |f| f.color as u32);
        Ok((root, doll))
    }

    /// The parts of something that flies.
    pub fn flying(&mut self, item: &Item) -> Vec<warhorn_render::library::Part> {
        let Some(mesh) = outfit::flying_mesh(item) else {
            return Vec::new();
        };
        let (images, materials) = (&mut *self.images, &mut *self.materials);
        (self.library).model(mesh, 0, &mut self.meshes, images, materials)
    }

    /// Spawns a horse under `root` and returns the entity with its
    /// [`Animator`].
    pub fn horse(&mut self, mesh: &str, root: Entity) -> Result<Entity, String> {
        let doll = self.doll(HORSE_SKELETON, root)?;
        self.wear(&doll, mesh, None);
        self.commands.entity(doll.entity).insert(doll.animator);
        Ok(doll.entity)
    }

    fn doll(&mut self, skeleton: &str, root: Entity) -> Result<Doll, String> {
        let skeleton = (self.library.data.skeleton(skeleton))
            .ok_or_else(|| format!("there is no skeleton {skeleton}"))?;
        let entity = (self.commands)
            .spawn((Transform::default(), Visibility::default(), ChildOf(root)))
            .id();
        let animator = (self.rigs).spawn(&mut self.commands, &mut self.bindposes, skeleton, entity);
        Ok(Doll {
            entity,
            animator,
            bones: skeleton.bones.iter().map(|b| b.name.clone()).collect(),
            skin: u32::MAX,
        })
    }

    /// Returns the meshes of the body armor.
    fn dress(&mut self, doll: &Doll, outfit: &Outfit, grips: [Form; 2]) -> Vec<Entity> {
        let skin = outfit.skin;
        let body = outfit.body.and_then(outfit::mesh).unwrap_or(&skin.body);
        let form = if outfit.woman && outfit.body.is_some() {
            Form::SkinnedAt(WOMAN)
        } else {
            Form::Skinned
        };
        let torso = self.wear_as(doll, body, form, None);

        match outfit.legs.and_then(outfit::mesh) {
            Some(boots) => {
                self.wear(doll, boots, None);
            }
            None => self.pair(doll, &skin.calf, ["calf.L", "calf.R"], [Form::Plain; 2]),
        }
        let hand = outfit.hands.and_then(outfit::mesh).unwrap_or(&skin.hand);
        self.pair(doll, hand, ["hand.L", "hand.R"], grips);

        if outfit.shows_head {
            let face = outfit.face.map(|f| (f.material.as_str(), u32::MAX));
            self.fix(doll, &skin.head, "head", Form::Mirrored, face);
        }
        let mut hair = |hair: &Option<Hair>, form| {
            if let Some(hair) = hair {
                let look = hair.material.map(|m| (m, hair.color));
                self.fix(doll, hair.mesh, "head", form, look);
            }
        };
        hair(&outfit.hair, Form::Plain);
        hair(&outfit.beard, Form::Mirrored);
        if let Some(item) = outfit.head
            && let Some(mesh) = outfit::mesh(item)
        {
            if item.flags & ATTACH_MASK == ATTACH_SKELETON {
                self.wear(doll, mesh, None);
            } else {
                self.fix(doll, mesh, "head", Form::Plain, None);
            }
        }
        torso
    }

    /// Hands, gloves and calves are stored for the left side; the mesh for
    /// the right side has the same name with another last letter.
    fn pair(&mut self, doll: &Doll, left: &str, bones: [&str; 2], forms: [Form; 2]) {
        self.fix(doll, left, bones[0], forms[0], None);
        let right = match left.char_indices().next_back() {
            Some((at, 'l')) => format!("{}r", &left[..at]),
            Some((at, 'L')) => format!("{}R", &left[..at]),
            _ => return,
        };
        self.fix(doll, &right, bones[1], forms[1], None);
    }

    /// Lets the parts of a model be simpler when they are far away.
    fn simplify(&mut self, mesh: &str, form: Form, parts: &[Entity]) {
        let (images, materials) = (&mut *self.images, &mut *self.materials);
        let levels = (self.library).levels(mesh, form, &mut self.meshes, images, materials);
        for (part, levels) in parts.iter().zip(levels) {
            if let Some(levels) = Levels::new(levels) {
                self.commands.entity(*part).insert(levels);
            }
        }
    }

    fn parts(
        &mut self,
        skin: u32,
        mesh: &str,
        form: Form,
        look: Option<(&str, u32)>,
    ) -> Vec<warhorn_render::library::Part> {
        let (images, materials) = (&mut *self.images, &mut *self.materials);
        let mut parts = (self.library).model_as(mesh, 0, form, &mut self.meshes, images, materials);
        for part in &mut parts {
            let bare = part.material_name.eq_ignore_ascii_case(SKIN);
            if let Some((name, color)) = look.or(bare.then_some((SKIN, skin))) {
                part.material = self.library.tinted(name, color, images, materials);
            }
        }
        parts
    }

    /// Adds a mesh that bends with the skeleton.
    fn wear(&mut self, doll: &Doll, mesh: &str, look: Option<(&str, u32)>) -> Vec<Entity> {
        self.wear_as(doll, mesh, Form::Skinned, look)
    }

    fn wear_as(
        &mut self,
        doll: &Doll,
        mesh: &str,
        form: Form,
        look: Option<(&str, u32)>,
    ) -> Vec<Entity> {
        let parts = self.parts(doll.skin, mesh, form, look);
        let parts: Vec<Entity> = (parts.into_iter())
            .map(|part| (doll.animator).skin(&mut self.commands, part, doll.entity))
            .collect();
        self.simplify(mesh, form, &parts);
        parts
    }

    /// Adds a mesh that is fixed to a bone.
    fn fix(
        &mut self,
        doll: &Doll,
        mesh: &str,
        bone: &str,
        form: Form,
        look: Option<(&str, u32)>,
    ) -> Vec<Entity> {
        let parts = self.parts(doll.skin, mesh, form, look);
        let parts: Vec<Entity> = (parts.into_iter())
            .filter_map(|part| (doll.animator).attach(&mut self.commands, part, doll.bone(bone)))
            .collect();
        self.simplify(mesh, form, &parts);
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use warhorn_data::Resources;
    use warhorn_render::pose::RestPose;
    use warhorn_vfs::GameDir;

    /// The lowest point of the given bones during an action.
    fn lowest(clip: &Clip, rest: &RestPose, bones: &[usize]) -> f32 {
        (0..=20)
            .map(|step| clip.pose(clip.duration * 0.999 * step as f32 / 20.0))
            .flat_map(|pose| {
                let model = pose.model(rest);
                bones.iter().map(move |b| model[*b].w_axis.z)
            })
            .fold(f32::MAX, f32::min)
    }

    /// The ankles are 4 cm above the ground in the rest pose. They must stay
    /// about there in every kind of step, and riders must sit on the horse.
    #[test]
    #[ignore = "needs the game"]
    fn feet_touch_the_ground() {
        let game = GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let library = Library::new(game.clone(), Resources::load(&game, "Native").unwrap());
        let human = library.data.skeleton("skel_human").unwrap();
        let rest = RestPose::new(human);
        let bone = |name: &str| human.bones.iter().position(|b| b.name == name).unwrap();
        let feet = [bone("foot.L"), bone("foot.R")];
        let mut checked = 0;
        for action in &module.actions {
            let steps = ["stand", "walk_", "run_", "turn_"];
            if !steps.iter().any(|s| action.name.starts_with(s)) {
                continue;
            }
            for clip in clips(&module, &library, &action.name).unwrap() {
                let height = lowest(&clip, &rest, &feet);
                assert!((-0.08..0.12).contains(&height), "{}: {height}", action.name);
                checked += 1;
            }
        }
        assert!(checked > 100, "{checked}");

        let ride = &clips(&module, &library, "ride_0").unwrap()[0];
        let horse = &clips(&module, &library, "horse_stand").unwrap()[0];
        let skeleton = library.data.skeleton(HORSE_SKELETON).unwrap();
        let back = horse.pose(0.0).model(&RestPose::new(skeleton))[2].w_axis.z;
        let pelvis = ride.pose(0.0).model(&rest)[0].w_axis.z;
        assert!((0.1..0.35).contains(&(pelvis - back)), "{pelvis} {back}");
    }

    /// The rows of the table of carried items, read as the specification says,
    /// put swords at the left hip, quivers at the right and shields on the back.
    #[test]
    #[ignore = "needs the game"]
    fn carried_items_hang_where_they_belong() {
        let game = GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let library = Library::new(game.clone(), Resources::load(&game, "Native").unwrap());
        let human = library.data.skeleton("skel_human").unwrap();
        let rest = RestPose::new(human);
        let mut seen = BTreeSet::new();
        for item in &module.items {
            let Some(hook) = carry::hook(item) else {
                continue;
            };
            let bone = human.bones.iter().position(|b| b.name == hook.bone);
            let place = rest.model[bone.unwrap()] * hook.place(carry::length(item));
            // Its place, and where a point halfway along it is.
            let at = place.transform_point3(Vec3::ZERO);
            let way = (item.capabilities >> 28) & 0x7f;
            let (side, front) = match way {
                // Left is -x, and y looks forward.
                0x01 | 0x02 | 0x0b | 0x0c | 0x14 | 0x21 => (at.x < -0.1, true),
                0x05 | 0x07 | 0x09 => (at.x > 0.1, true),
                0x03 | 0x0a => (at.x < 0.0, at.y > 0.1),
                0x04 => (at.x > 0.0, at.y > 0.1),
                0x22 => (true, at.y > 0.0),
                _ => (at.x.abs() < 0.45, at.y < -0.08),
            };
            assert!(side && front, "{} of way {way:#x} is at {at}", item.id);
            assert!((0.5..1.9).contains(&at.z), "{} is at {at}", item.id);
            seen.insert(way);
        }
        assert!(seen.len() > 12, "{seen:?}");
    }

    /// Shields are flat and face along z, and their longest side is a mix of x
    /// and y that points up when they are held right.
    #[test]
    #[ignore = "needs the game"]
    fn raised_shields_cover_the_chest() {
        let game = GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let library = Library::new(game.clone(), Resources::load(&game, "Native").unwrap());
        let human = library.data.skeleton("skel_human").unwrap();
        let item = |id: &str| module.items.iter().find(|i| i.id == id).unwrap();
        let shield = item("itm_tab_shield_kite_a");
        let bone = (human.bones.iter())
            .position(|b| b.name == holder(shield))
            .unwrap();
        let clip = &clips(&module, &library, "defend_shield_keep").unwrap()[0];
        let arm = clip.pose(0.0).model(&RestPose::new(human))[bone];
        let front = arm.transform_vector3(Vec3::Z);
        let up = arm.transform_vector3(Vec3::new(1.0, 1.0, 0.0).normalize());
        assert!(front.y > 0.9, "it faces {front}");
        assert!(up.z > 0.85, "its top is at {up}");
        let middle = arm.transform_point3(Vec3::ZERO);
        assert!(middle.y > 0.2 && (1.0..1.5).contains(&middle.z), "{middle}");
        assert_eq!(holder(item("itm_hunting_bow")), LEFT);
        assert_eq!(holder(item("itm_sword_medieval_a")), RIGHT);
    }

    #[test]
    #[ignore = "needs the game"]
    fn arms_can_be_painted_on_everything_that_carries_them() {
        let game = GameDir::discover(None).unwrap();
        let module = Arc::new(warhorn_data::module::load(&game, "Native").unwrap());
        let data = Resources::load(&game, "Native").unwrap();
        let mut library = Library::new(game.clone(), data);
        let mut campaign = crate::props::Campaign::new(Arc::clone(&module), false);
        let lord = module.troops.iter().position(|t| t.id == "trp_knight_1_1");
        let (mut images, mut materials) = (Assets::default(), Assets::default());
        let mut painted = 0;
        for item in &module.items {
            let lord = lord.unwrap() as i64;
            let Some(picture) = tableaux::heraldry(&mut campaign.0, item, NOBODY, lord) else {
                continue;
            };
            let (material, painting) = painting(&module, &picture).unwrap();
            assert_eq!(painting.layers.len(), picture.layers.len(), "{}", item.id);
            library.painted(material, &painting, &mut images, &mut materials);
            painted += 1;
        }
        assert_eq!(painted, 29);
        assert!(library.missing.is_empty(), "{:?}", library.missing);
    }

    #[test]
    #[ignore = "needs the game"]
    fn only_known_animations_are_missing() {
        let game = GameDir::discover(None).unwrap();
        let module = warhorn_data::module::load(&game, "Native").unwrap();
        let library = Library::new(game.clone(), Resources::load(&game, "Native").unwrap());
        let missing: BTreeSet<String> = (module.actions.iter())
            .filter_map(|a| clips(&module, &library, &a.name).err())
            .collect();
        // Muskets, pistols and crouching; see docs/PLAN.md, section 3.8.
        assert_eq!(missing.len(), 13, "{missing:?}");
    }
}
