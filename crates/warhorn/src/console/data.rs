//! Commands about the files of the game: the module and the resources.

use bevy::prelude::*;
use warhorn_audio::Bank;
use warhorn_data::Module;
use warhorn_formats::text::decode;
use warhorn_render::Library;
use warhorn_world::listing::{self, KINDS};

use super::{Answer, Command, cut, look, need, need_module};

pub const COMMANDS: &[Command] = &[
    look(
        "module",
        "",
        "the files of the module and their records",
        module,
    ),
    look(
        "find",
        "<text>",
        "records whose id or name has this text",
        find,
    ),
    look(
        "show",
        "<id>",
        "the data of a record, such as trp_looter",
        show,
    ),
    look(
        "code",
        "<name>",
        "the code of scripts, menus and items; =name for one",
        code,
    ),
    look(
        "resource",
        "<name>",
        "meshes, materials, textures and the like",
        resource,
    ),
    look("missing", "", "what could not be found or used", missing),
];

/// Lines of a list that has no end.
const MOST: usize = 60;

fn module(app: &mut World, _: &[&str]) -> Answer {
    let module = need_module(app)?;
    let mut out = vec![format!("{} from {} files", module.name, module.files.len())];
    let files: Vec<String> = (module.files.iter())
        .map(|(file, count)| format!("{count:>7} {file:<26}"))
        .collect();
    out.extend(
        files
            .chunks(3)
            .map(|part| part.join("").trim_end().to_owned()),
    );
    Ok(out.join("\n"))
}

pub fn kind(tag: u8) -> &'static str {
    KINDS.iter().find(|k| k.0 == tag).map_or("?", |k| k.1)
}

/// What players call a record, if they do.
pub fn title(module: &Module, tag: u8, index: usize) -> Option<String> {
    let name = match tag {
        listing::TROOP => module.troops.get(index).map(|t| &t.name),
        listing::ITEM => module.items.get(index).map(|i| &i.name),
        listing::PARTY => module.parties.get(index).map(|p| &p.name),
        listing::FACTION => module.factions.get(index).map(|f| &f.name),
        _ => None,
    };
    name.map(|n| decode(n))
}

fn find(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let wanted = words.join(" ").to_lowercase();
    let wanted = wanted.trim_start_matches('$');
    if wanted.is_empty() {
        return Err("what?".to_owned());
    }
    let mut out: Vec<String> = Vec::new();
    for (tag, index, id) in listing::ids(&module) {
        let name = title(&module, tag, index).unwrap_or_default();
        if id.to_lowercase().contains(wanted) || name.to_lowercase().contains(wanted) {
            out.push(
                format!("{:<14} {index:>5} {id}  {name}", kind(tag))
                    .trim_end()
                    .to_owned(),
            );
        }
    }
    let globals = module.variables.iter().enumerate();
    out.extend(
        globals
            .filter(|(_, name)| name.to_lowercase().contains(wanted))
            .map(|(index, name)| format!("{:<14} {index:>5} ${name}", "global")),
    );
    if out.is_empty() {
        return Err(format!("nothing is called {wanted:?}"));
    }
    Ok(cut(out, MOST))
}

fn show(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let wanted = words.first().ok_or("which record?")?;
    let found = listing::find(&module, wanted);
    let (tag, index) = found.ok_or_else(|| {
        let starts: Vec<&str> = KINDS.iter().map(|k| k.2).collect();
        format!(
            "there is no {wanted:?}; ids begin with {}",
            starts.join(", ")
        )
    })?;
    let text = listing::record(&module, tag, index).unwrap_or_default();
    let title = format!("{} {index}", kind(tag));
    let lines = std::iter::once(title).chain(text.lines().map(str::to_owned));
    Ok(cut(lines.collect(), 200))
}

fn code(app: &mut World, words: &[&str]) -> Answer {
    let module = need_module(app)?;
    let wanted = words.first().ok_or("of what?")?;
    // Scripts have no `script_` in their own names.
    let bare = wanted.replacen("script_", "", 1);
    let text = listing::code(&module, wanted).or_else(|| listing::code(&module, &bare));
    let text = text.ok_or_else(|| format!("nothing with code is called {wanted:?}"))?;
    Ok(cut(text.lines().map(str::to_owned).collect(), 1500))
}

fn resource(app: &mut World, words: &[&str]) -> Answer {
    let library = need::<Library>(app, "no resources are loaded")?;
    let data = &library.data;
    let name = words.first().ok_or("which one?")?;
    let mut out = Vec::new();
    for lod in 0..data.lod_count(name) {
        for mesh in data.model(name, lod) {
            out.push(format!(
                "mesh {}, level {lod}: {} vertices, {} triangles, material {}, flags {:#x}, \
                 {} bones, {} frames",
                mesh.name,
                mesh.vertices.len(),
                mesh.triangles.len(),
                mesh.material,
                mesh.flags,
                mesh.skinning.len(),
                mesh.frames.len()
            ));
        }
    }
    if let Some(material) = data.material(name) {
        let textures = material.textures.iter().filter(|t| *t != "none");
        let textures: Vec<&str> = textures.map(String::as_str).collect();
        out.push(format!(
            "material {}: shader {}, textures {}, flags {:#x}, numbers {:?}",
            material.name,
            material.shader,
            textures.join(" "),
            material.flags,
            material.parameters
        ));
    }
    if let Some(body) = data.body(name) {
        out.push(format!(
            "collision body {}: {} parts",
            body.name,
            body.parts.len()
        ));
    }
    if let Some(skeleton) = data.skeleton(name) {
        let bones: Vec<&str> = skeleton.bones.iter().map(|b| b.name.as_str()).collect();
        out.push(format!("skeleton {}: {}", skeleton.name, bones.join(" ")));
    }
    if let Some(animation) = data.animation(name) {
        let keys: usize = animation.bones.iter().map(Vec::len).sum();
        let last = animation.bones.iter().flatten().map(|k| k.frame).max();
        out.push(format!(
            "animation {}: {} bones, {keys} keys, up to frame {}",
            animation.name,
            animation.bones.len(),
            last.unwrap_or(0)
        ));
    }
    let files = [
        ("texture", data.texture(name)),
        ("sound", data.sound(name)),
        ("track", data.track(name)),
    ];
    let files = files
        .iter()
        .filter_map(|(what, file)| Some((what, (*file)?)));
    out.extend(files.map(|(what, file)| format!("{what} {}", file.display())));
    if out.is_empty() {
        let wanted = name.to_lowercase();
        let near = data.mesh_names.iter().filter(|m| m.contains(&wanted));
        let near: Vec<String> = near.cloned().collect();
        if near.is_empty() {
            return Err(format!("no resource is called {name:?}"));
        }
        out.push(format!(
            "no resource is called {name:?}, but there are the meshes"
        ));
        out.push(cut(near, MOST));
    }
    Ok(out.join("\n"))
}

fn missing(app: &mut World, _: &[&str]) -> Answer {
    let mut out = Vec::new();
    if let Some(library) = app.get_resource::<Library>() {
        out.extend(
            library
                .data
                .warnings
                .iter()
                .map(|w| format!("resources: {w}")),
        );
        out.extend(library.missing.iter().map(|m| format!("scene: {m}")));
    }
    if let Some(bank) = app.get_resource::<Bank>() {
        out.extend(bank.missing.iter().map(|m| format!("sound: {m}")));
    }
    if out.is_empty() {
        return Ok("nothing is missing so far".to_owned());
    }
    Ok(cut(out, 200))
}
