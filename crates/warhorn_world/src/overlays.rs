//! Presentations: the screens that scripts build out of overlays. Positions are
//! fractions of the screen as in interface meshes: x runs from 0 to 1 to the
//! right, y from 0 to 0.75 up.

use warhorn_script::{Call, Entry, Fault, Machine, OK, Outcome, Position, done, op, partial};

use crate::{World, record};

/// When the triggers of a presentation run.
const ON_LOAD: f32 = -60.0;
const ON_FRAME: f32 = -61.0;
const ON_CHANGE: f32 = -62.0;
const ON_POINT: f32 = -63.0;
const ON_PRESS: f32 = -64.0;

/// The flag of a presentation that only shows something: it takes no mouse and
/// stays over a scene, which goes on. Those without it that run over a scene
/// take the mouse from the fight while they are up.
const SHOWS_ONLY: i64 = 0x1;

/// How text is placed.
pub mod text_flags {
    pub const LEFT: i64 = 0x4;
    pub const RIGHT: i64 = 0x8;
    pub const CENTER: i64 = 0x10;
    pub const SCROLLABLE: i64 = 0x2000;
    pub const OUTLINE: i64 = 0x1_0000;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    /// A picture: a mesh resource of the module.
    Mesh(i64),
    /// A button with text.
    Button,
    /// A button that is a picture, and its picture when pressed.
    ImageButton(i64, i64),
    CheckBox(i64, i64),
    Slider,
    NumberBox,
    Progress,
    /// Choosing one of the items, by arrows.
    Combo,
    /// A list of the items, one of which is chosen by pressing it.
    List,
    TextBox,
    /// Pictures that need a render of their own, such as faces and banners.
    Tableau(i64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    pub kind: Kind,
    pub text: String,
    pub flags: i64,
    pub position: [f32; 2],
    pub size: [f32; 2],
    /// 0xRRGGBB and the alpha from 0 to 255.
    pub color: Option<i64>,
    pub alpha: i64,
    pub highlight: Option<i64>,
    pub value: i64,
    pub bounds: [i64; 2],
    pub items: Vec<String>,
    pub visible: bool,
    /// Degrees by which a picture is turned, counterclockwise.
    pub turn: f32,
    /// The area of a container, and the container an overlay is in.
    pub area: Option<[f32; 2]>,
    pub container: Option<usize>,
}

impl Overlay {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            text: String::new(),
            flags: 0,
            position: [0.0; 2],
            size: [1.0; 2],
            color: None,
            alpha: 255,
            highlight: None,
            value: 0,
            bounds: [0, 100],
            items: Vec::new(),
            visible: true,
            turn: 0.0,
            area: None,
            container: None,
        }
    }

    pub fn is_button(&self) -> bool {
        matches!(
            self.kind,
            Kind::Button | Kind::ImageButton(..) | Kind::CheckBox(..) | Kind::Combo | Kind::List
        )
    }
}

/// The presentation that is running.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Presentation {
    pub id: i64,
    /// A scene goes on under it: one that takes no mouse, and whatever has
    /// been started over a scene.
    pub over_scene: bool,
    /// Over a scene: the player answers it with the mouse, which the fight
    /// does without meanwhile.
    pub takes_mouse: bool,
    pub overlays: Vec<Overlay>,
    /// The box about an item that a script shows.
    pub details: Option<Details>,
    /// Hundredths of a second left; zero ends it.
    pub duration: i64,
    /// Hundredths of a second since it started.
    age: i64,
    /// The last press of a key that it has seen.
    seen: u64,
    container: Option<usize>,
}

/// What a script wants to be told about an item, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    pub item: i64,
    pub modifier: i64,
    pub at: [f32; 2],
    /// Percent of the value of the item that is its price; 0 for none.
    pub price: i64,
    /// What is written there. Whoever shows the presentation writes it.
    pub lines: Vec<String>,
}

impl Presentation {
    pub fn is_over(&self) -> bool {
        self.duration <= 0
    }
}

/// Starts a presentation: runs what builds it.
pub fn start(machine: &mut Machine<World>, id: i64) -> Result<(), Fault> {
    let module = machine.host.module.clone();
    let Some(found) = usize::try_from(id)
        .ok()
        .and_then(|i| module.presentations.get(i))
    else {
        return Err(Fault(format!("there is no presentation {id}")));
    };
    // The press that opens it is not one of those that it answers.
    let seen = machine.host.ui.keys.of_frame().1;
    machine.host.ui.presentation = Some(Presentation {
        id,
        over_scene: found.flags & SHOWS_ONLY != 0,
        duration: 1,
        seen,
        ..Presentation::default()
    });
    machine.host.ui.keys.watch(Some((seen, seen)));
    run(machine, found, ON_LOAD, &[]);
    machine.host.ui.keys.watch(None);
    Ok(())
}

fn run(
    machine: &mut Machine<World>,
    presentation: &warhorn_formats::text::Presentation,
    when: f32,
    parameters: &[i64],
) {
    for trigger in presentation.triggers.iter().filter(|t| t.interval == when) {
        let code = warhorn_script::Code::new(&trigger.operations);
        machine.run(&code, &presentation.id, parameters);
    }
}

fn current(machine: &Machine<World>) -> Option<(i64, std::sync::Arc<warhorn_data::Module>)> {
    let shown = machine.host.ui.presentation.as_ref()?;
    Some((shown.id, machine.host.module.clone()))
}

/// Tells the presentation that the player pressed or changed an overlay.
pub fn change(machine: &mut Machine<World>, overlay: usize, value: i64) {
    let Some(shown) = machine.host.ui.presentation.as_mut() else {
        return;
    };
    if let Some(found) = shown.overlays.get_mut(overlay) {
        found.value = value;
    }
    if let Some((id, module)) = current(machine)
        && let Some(found) = module.presentations.get(id as usize)
    {
        run(machine, found, ON_CHANGE, &[overlay as i64, value]);
    }
}

/// The mouse has come over an overlay, or has left it.
pub fn point_at(machine: &mut Machine<World>, overlay: usize, leaves: bool) {
    tell(machine, ON_POINT, &[overlay as i64, i64::from(leaves)]);
}

/// A button of the mouse is pressed on an overlay. That the left one is 0 and
/// the right one 1 is an estimate.
pub fn press_on(machine: &mut Machine<World>, overlay: usize, button: i64) {
    tell(machine, ON_PRESS, &[overlay as i64, button]);
}

fn tell(machine: &mut Machine<World>, event: f32, parameters: &[i64]) {
    if let Some((id, module)) = current(machine)
        && let Some(found) = module.presentations.get(id as usize)
    {
        run(machine, found, event, parameters);
    }
}

/// One frame of the presentation, `hundredths` of a second long. Its trigger
/// is told the milliseconds since the presentation started. The unit is taken
/// from what the scripts of the modules compare it with: 200 before a key
/// closes, 285 before a held key repeats, and up to 110500 in the credits.
pub fn frame(machine: &mut Machine<World>, hundredths: i64) {
    let Some((id, module)) = current(machine) else {
        return;
    };
    // What was pressed since it ran last, however many frames ago.
    let upto = machine.host.ui.keys.of_frame().1;
    let (mut after, mut age) = (upto, hundredths);
    if let Some(shown) = machine.host.ui.presentation.as_mut() {
        shown.duration -= hundredths;
        shown.age += hundredths;
        age = shown.age;
        after = std::mem::replace(&mut shown.seen, upto);
    }
    if let Some(found) = module.presentations.get(id as usize) {
        machine.host.ui.keys.watch(Some((after, upto)));
        run(machine, found, ON_FRAME, &[age * 10]);
        machine.host.ui.keys.watch(None);
    }
}

fn shows_only(world: &World, id: i64) -> bool {
    let found = usize::try_from(id).ok();
    let found = found.and_then(|i| world.module.presentations.get(i));
    found.is_some_and(|p| p.flags & SHOWS_ONLY != 0)
}

/// Whether a presentation that was asked for in a scene is shown over it while
/// the scene goes on: one that takes no mouse, and the one with the orders.
pub fn runs_over_the_scene(world: &World, id: i64) -> bool {
    shows_only(world, id) || world.ui.over_scene == Some(id)
}

/// What a running scene does for presentations that only show something: starts
/// the one that was asked for, lets the one that is there live, and takes it away
/// when it is over. Those that the player has to answer are left to the screens.
pub fn over_the_scene(machine: &mut Machine<World>, hundredths: i64) {
    let world = &machine.host;
    let asked = world.ui.start_presentation;
    let asked = asked.filter(|&id| runs_over_the_scene(world, id));
    if let Some(id) = asked {
        machine.host.ui.start_presentation = None;
        // The presentation is there, so starting it cannot fail.
        let _ = start(machine, id);
        let takes_mouse = !shows_only(&machine.host, id);
        if let Some(shown) = machine.host.ui.presentation.as_mut() {
            (shown.over_scene, shown.takes_mouse) = (true, takes_mouse);
        }
    } else if hundredths > 0
        && machine
            .host
            .ui
            .presentation
            .as_ref()
            .is_some_and(|p| p.over_scene)
    {
        frame(machine, hundredths);
    }
    let shown = machine.host.ui.presentation.as_ref();
    if shown.is_some_and(|p| p.over_scene && p.is_over()) {
        machine.host.ui.presentation = None;
    }
}

fn shown(w: &mut World) -> Result<&mut Presentation, Fault> {
    let shown = w.ui.presentation.as_mut();
    shown.ok_or_else(|| Fault::from("no presentation is running"))
}

fn create(w: &mut World, c: &mut Call, kind: Kind) -> Result<usize, Fault> {
    let shown = shown(w)?;
    let id = shown.overlays.len();
    let mut overlay = Overlay::new(kind);
    overlay.container = shown.container;
    shown.overlays.push(overlay);
    c.set(0, id as i64)?;
    Ok(id)
}

fn with(w: &mut World, c: &Call, change: impl FnOnce(&mut Overlay)) -> Outcome {
    let id = c.int(0)?;
    let shown = shown(w)?;
    let overlay = usize::try_from(id)
        .ok()
        .and_then(|i| shown.overlays.get_mut(i));
    change(overlay.ok_or_else(|| Fault(format!("there is no overlay {id}")))?);
    OK
}

fn details(w: &mut World, item: i64, modifier: i64, at: [f32; 2], price: i64) -> Outcome {
    record(&w.module.items, item, "item")?;
    shown(w)?.details = Some(Details {
        item,
        modifier,
        at,
        price,
        lines: Vec::new(),
    });
    OK
}

fn point(c: &Call, index: usize) -> Result<[f32; 2], Fault> {
    let position = c.position(index)?;
    Ok([position.origin[0], position.origin[1]])
}

fn labelled(w: &mut World, c: &mut Call, kind: Kind) -> Outcome {
    let (text, flags) = (c.text(w, 1)?, c.int_or(2, 0)?);
    let id = create(w, c, kind)?;
    let overlay = &mut shown(w)?.overlays[id];
    (overlay.text, overlay.flags) = (text, flags);
    OK
}

fn bounded(w: &mut World, c: &mut Call, kind: Kind) -> Outcome {
    let bounds = [c.int_or(1, 0)?, c.int_or(2, 100)?];
    let id = create(w, c, kind)?;
    let overlay = &mut shown(w)?.overlays[id];
    (overlay.bounds, overlay.value) = (bounds, bounds[0]);
    OK
}

fn plain(w: &mut World, c: &mut Call, kind: Kind) -> Outcome {
    create(w, c, kind)?;
    OK
}

pub(crate) fn find(opcode: u32) -> Option<Entry<World>> {
    creating(opcode).or_else(|| changing(opcode))
}

fn creating(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::create_text_overlay => done(|w, c| labelled(w, c, Kind::Text)),
        op::create_button_overlay
        | op::create_game_button_overlay
        | op::create_in_game_button_overlay => done(|w, c| labelled(w, c, Kind::Button)),
        op::create_mesh_overlay => done(|w, c| {
            let kind = Kind::Mesh(c.int(1)?);
            plain(w, c, kind)
        }),
        op::create_image_button_overlay => done(|w, c| {
            let kind = Kind::ImageButton(c.int(1)?, c.int(2)?);
            plain(w, c, kind)
        }),
        op::create_check_box_overlay => done(|w, c| {
            let kind = Kind::CheckBox(c.int(1)?, c.int(2)?);
            plain(w, c, kind)
        }),
        op::create_slider_overlay => done(|w, c| bounded(w, c, Kind::Slider)),
        op::create_number_box_overlay => done(|w, c| bounded(w, c, Kind::NumberBox)),
        op::create_progress_overlay => done(|w, c| bounded(w, c, Kind::Progress)),
        op::create_combo_button_overlay | op::create_combo_label_overlay => {
            done(|w, c| plain(w, c, Kind::Combo))
        }
        op::create_listbox_overlay => done(|w, c| plain(w, c, Kind::List)),
        op::create_simple_text_box_overlay => partial(|w, c| plain(w, c, Kind::TextBox)),
        // Faces, banners and items in frames are not rendered yet.
        op::create_mesh_overlay_with_tableau_material
        | op::create_image_button_overlay_with_tableau_material => partial(|w, c| {
            let kind = Kind::Tableau(c.int(1)?);
            plain(w, c, kind)
        }),
        op::create_mesh_overlay_with_item_id => partial(|w, c| plain(w, c, Kind::Tableau(-1))),
        _ => return None,
    })
}

fn changing(opcode: u32) -> Option<Entry<World>> {
    Some(match opcode {
        op::overlay_get_position => done(|w, c| {
            let id = c.int(1)?;
            let overlay = usize::try_from(id).ok();
            let at = overlay.and_then(|i| shown(w).ok()?.overlays.get(i).map(|o| o.position));
            let [x, y] = at.ok_or_else(|| Fault(format!("there is no overlay {id}")))?;
            let position = Position {
                origin: [x, y, 0.0],
                ..Position::default()
            };
            c.set_position(0, position)?;
            OK
        }),
        // The third number is a percentage of the value for a price; that 0
        // shows none is an estimate.
        op::show_item_details => partial(|w, c| {
            let (item, at, price) = (c.int(0)?, point(c, 1)?, c.int_or(2, 0)?);
            details(w, item, 0, at, price)
        }),
        op::show_item_details_with_modifier => partial(|w, c| {
            let (item, modifier) = (c.int(0)?, c.int(1)?);
            let (at, price) = (point(c, 2)?, c.int_or(3, 0)?);
            details(w, item, modifier, at, price)
        }),
        op::close_item_details => done(|w, _| {
            shown(w)?.details = None;
            OK
        }),
        op::overlay_set_position => done(|w, c| {
            let at = point(c, 1)?;
            with(w, c, |o| o.position = at)
        }),
        // The change happens at once, not over time.
        op::overlay_animate_to_position => partial(|w, c| {
            let at = point(c, 2)?;
            with(w, c, |o| o.position = at)
        }),
        op::overlay_set_size => done(|w, c| {
            let size = point(c, 1)?;
            with(w, c, |o| o.size = size)
        }),
        op::overlay_animate_to_size => partial(|w, c| {
            let size = point(c, 2)?;
            with(w, c, |o| o.size = size)
        }),
        // Only the turn around the line of sight is seen on the flat screen.
        op::overlay_set_mesh_rotation => partial(|w, c| {
            let turn = c.position(1)?.angle(2);
            with(w, c, |overlay| overlay.turn = turn)
        }),
        op::overlay_set_area_size => done(|w, c| {
            let area = point(c, 1)?;
            with(w, c, |o| o.area = Some(area))
        }),
        op::overlay_set_color => done(|w, c| {
            let color = c.int(1)?;
            with(w, c, |o| o.color = Some(color))
        }),
        op::overlay_animate_to_color => partial(|w, c| {
            let color = c.int(2)?;
            with(w, c, |o| o.color = Some(color))
        }),
        op::overlay_set_hilight_color => done(|w, c| {
            let color = c.int(1)?;
            with(w, c, |o| o.highlight = Some(color))
        }),
        op::overlay_set_alpha => done(|w, c| {
            let alpha = c.int(1)?;
            with(w, c, |o| o.alpha = alpha)
        }),
        op::overlay_animate_to_alpha => partial(|w, c| {
            let alpha = c.int(2)?;
            with(w, c, |o| o.alpha = alpha)
        }),
        op::overlay_set_text => done(|w, c| {
            let text = c.text(w, 1)?;
            with(w, c, |o| o.text = text)
        }),
        op::overlay_set_val => done(|w, c| {
            let value = c.int(1)?;
            with(w, c, |o| o.value = value)
        }),
        op::overlay_set_boundaries => done(|w, c| {
            let bounds = [c.int(1)?, c.int(2)?];
            with(w, c, |o| o.bounds = bounds)
        }),
        op::overlay_add_item => done(|w, c| {
            let item = c.text(w, 1)?;
            with(w, c, |o| o.items.push(item))
        }),
        op::overlay_set_display => done(|w, c| {
            let visible = c.int(1)? != 0;
            with(w, c, |o| o.visible = visible)
        }),
        op::set_container_overlay => done(|w, c| {
            let id = c.int(0)?;
            shown(w)?.container = usize::try_from(id).ok();
            OK
        }),
        op::presentation_set_duration => done(|w, c| {
            let duration = c.int(0)?;
            shown(w)?.duration = duration;
            OK
        }),
        op::is_presentation_active => done(|w, c| {
            let id = c.int(0)?;
            Ok(w.ui.presentation.as_ref().is_some_and(|p| p.id == id))
        }),
        op::overlay_set_tooltip | op::overlay_obtain_focus => partial(|_, _| OK),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use warhorn_data::Module;
    use warhorn_formats::text::{Item, Operation, Presentation as Record, Trigger};
    use warhorn_script::op;

    use super::*;

    fn fish() -> Item {
        Item {
            id: "itm_fish".to_owned(),
            name: "Fish".to_owned(),
            plural: "Fish".to_owned(),
            meshes: Vec::new(),
            flags: 11,
            capabilities: 0,
            value: 10,
            modifiers: 0,
            weight: 1.0,
            abundance: 100,
            stats: [0; 11],
            factions: Vec::new(),
            triggers: Vec::new(),
        }
    }

    #[test]
    fn the_mouse_is_told_to_the_presentation() {
        const REGISTER: i64 = 1 << 56;
        let step = |opcode: u32, arguments: &[i64]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let on = |interval, operations| Trigger {
            interval,
            operations,
        };
        let presentation = Record {
            id: "prsnt_shop".to_owned(),
            flags: 0,
            mesh: "none".to_owned(),
            triggers: vec![
                on(
                    ON_LOAD,
                    vec![
                        step(op::create_text_overlay, &[REGISTER, 0, 0]),
                        step(op::position_set_x, &[1, 300]),
                        step(op::position_set_y, &[1, 500]),
                        step(op::overlay_set_position, &[0, 1]),
                        step(op::overlay_get_position, &[2, 0]),
                    ],
                ),
                // Shows the box while the mouse is there.
                on(
                    ON_POINT,
                    vec![
                        step(op::val_add, &[REGISTER | 1, 1]),
                        step(op::store_trigger_param_2, &[REGISTER | 2]),
                        step(op::try_begin, &[]),
                        step(op::eq, &[REGISTER | 2, 0]),
                        step(op::show_item_details, &[0, 2, 100]),
                        step(op::else_try, &[]),
                        step(op::close_item_details, &[]),
                        step(op::try_end, &[]),
                    ],
                ),
                on(
                    ON_PRESS,
                    vec![step(op::store_trigger_param_2, &[REGISTER | 3])],
                ),
            ],
        };
        let module = Module {
            presentations: vec![presentation],
            items: vec![fish()],
            // Text overlays take a string.
            strings: vec![warhorn_formats::text::Named {
                id: "str_none".to_owned(),
                text: String::new(),
            }],
            ..Module::default()
        };
        let mut machine = crate::campaign(Arc::new(module), 1);
        start(&mut machine, 0).unwrap();
        let shown = |machine: &Machine<World>| machine.host.ui.presentation.clone().unwrap();
        point_at(&mut machine, 0, false);
        let details = shown(&machine).details.expect("the box");
        assert_eq!((details.item, details.price), (0, 100));
        assert_eq!(details.at, shown(&machine).overlays[0].position);
        press_on(&mut machine, 0, 1);
        point_at(&mut machine, 0, true);
        assert!(shown(&machine).details.is_none());
        assert_eq!(machine.state.registers[1..4], [2, 1, 1]);
        assert!(machine.report.faults.is_empty(), "{:?}", machine.report);
    }

    #[test]
    fn a_map_over_a_scene_takes_the_mouse_and_stays() {
        const REGISTER: i64 = 1 << 56;
        let step = |opcode: u32, arguments: &[i64]| Operation {
            opcode,
            negated: false,
            this_or_next: false,
            arguments: arguments.to_vec(),
        };
        let on = |interval, operations| Trigger {
            interval,
            operations,
        };
        let map = Record {
            id: "prsnt_map".to_owned(),
            flags: 0,
            mesh: "none".to_owned(),
            triggers: vec![
                on(
                    ON_LOAD,
                    vec![
                        step(op::presentation_set_duration, &[100]),
                        step(op::create_listbox_overlay, &[REGISTER, 0, 0]),
                        step(op::create_mesh_overlay, &[REGISTER | 1, 0]),
                        step(op::init_position, &[1]),
                        step(op::position_rotate_z, &[1, 90]),
                        step(op::overlay_set_mesh_rotation, &[REGISTER | 1, 1]),
                    ],
                ),
                // Chooses two groups, names another team's, and starts itself
                // anew, as a choice that rebuilds the screen does.
                on(
                    ON_CHANGE,
                    vec![
                        step(op::team_set_order_listener, &[0, -1]),
                        step(op::team_set_order_listener, &[0, 2, 1]),
                        step(op::team_set_order_listener, &[0, 3, 1]),
                        step(op::team_set_order_listener, &[1, 5]),
                        step(op::start_presentation, &[0]),
                    ],
                ),
            ],
        };
        let module = Module {
            presentations: vec![map],
            strings: vec![warhorn_formats::text::Named {
                id: "str_none".to_owned(),
                text: String::new(),
            }],
            ..Module::default()
        };
        let mut machine = crate::campaign(Arc::new(module), 1);
        // As the key for the orders does while a battle runs.
        machine.host.ui.over_scene = Some(0);
        machine.host.ui.start_presentation = Some(0);
        over_the_scene(&mut machine, 1);
        let shown = |machine: &Machine<World>| machine.host.ui.presentation.clone().unwrap();
        assert!(shown(&machine).over_scene && shown(&machine).takes_mouse);
        assert_eq!(shown(&machine).overlays[0].kind, Kind::List);
        assert!((shown(&machine).overlays[1].turn - 90.0).abs() < 0.01);
        change(&mut machine, 0, 1);
        assert_eq!(machine.host.ui.order_listener, Some(2));
        assert_eq!(machine.host.ui.over_scene, Some(0));
        over_the_scene(&mut machine, 1);
        assert_eq!(machine.host.ui.start_presentation, None);
        assert!(shown(&machine).takes_mouse);
        assert!(machine.report.faults.is_empty(), "{:?}", machine.report);
    }

    #[test]
    fn what_only_shows_stays_over_the_scene() {
        let record = |id: &str, flags| Record {
            id: id.to_owned(),
            flags,
            mesh: "none".to_owned(),
            triggers: vec![Trigger {
                interval: ON_LOAD,
                // For three hundredths of a second.
                operations: vec![Operation {
                    opcode: warhorn_script::op::presentation_set_duration,
                    negated: false,
                    this_or_next: false,
                    arguments: vec![3],
                }],
            }],
        };
        let module = Module {
            presentations: vec![
                record("prsnt_counter", SHOWS_ONLY),
                record("prsnt_window", 0),
            ],
            ..Module::default()
        };
        let mut machine = crate::campaign(Arc::new(module), 1);
        // A window is left to the screens.
        machine.host.ui.start_presentation = Some(1);
        over_the_scene(&mut machine, 1);
        assert_eq!(machine.host.ui.start_presentation, Some(1));
        assert!(machine.host.ui.presentation.is_none());
        machine.host.ui.start_presentation = Some(0);
        over_the_scene(&mut machine, 1);
        assert_eq!(machine.host.ui.start_presentation, None);
        let shown = |machine: &Machine<World>| machine.host.ui.presentation.clone();
        assert!(shown(&machine).is_some_and(|p| p.over_scene && !p.takes_mouse && p.id == 0));
        over_the_scene(&mut machine, 2);
        assert!(shown(&machine).is_some());
        over_the_scene(&mut machine, 2);
        assert!(shown(&machine).is_none());
    }
}
