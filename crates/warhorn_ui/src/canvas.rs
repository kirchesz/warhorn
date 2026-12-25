//! What is on the screen: textured triangles from back to front, and the areas
//! that can be pressed.

use warhorn_data::Font;
use warhorn_formats::brf;
use warhorn_world::links;

use crate::options::Slide;
use crate::session::Action;
use crate::text::{self, Align};

/// Pixels of the atlas at the edge of a letter that are not drawn.
const GLYPH_EDGE: f32 = 2.0;
/// How much more of their color dark letters get.
const DYED: f32 = 1.4;

/// What the triangles of a piece are painted with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Plain,
    /// The atlas of the font, for dark letters or for light ones.
    Font {
        dark: bool,
    },
    /// A material of the module, or else a texture of this name.
    Material(String),
    /// Someone who stands before the camera, by the number among
    /// [`Canvas::figures`].
    Figure(usize),
}

/// How many figures can be on the screen at once.
pub const FIGURES: usize = 2;

/// Which picture of someone a window wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    Bags,
    Character,
    Party,
    /// The head and the shoulders, on a page of the notes.
    Portrait,
    /// Not a person but a place of the map.
    Place,
}

/// Someone whose picture belongs to a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figure {
    /// A troop, or a party for a place.
    pub who: i64,
    pub stance: Stance,
    pub size: [f32; 2],
}

/// How an item lies in its place.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lie {
    #[default]
    Upright,
    /// From the lower left corner to the upper right one.
    Blade,
    /// With the point in the upper left corner.
    Arrow,
    /// With the bow in the lower left corner.
    Crossbow,
}

/// A list that is longer than its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub list: usize,
    /// Where the wheel of the mouse moves it.
    pub min: [f32; 2],
    pub max: [f32; 2],
    /// The bar at the side.
    pub track: [[f32; 2]; 2],
    /// The first line that is shown, and the last one that can be the first.
    pub top: usize,
    pub most: usize,
    /// Lines that go with one step of the wheel.
    pub step: usize,
}

#[derive(Debug, Clone)]
pub struct Piece {
    pub picture: Picture,
    pub positions: Vec<[f32; 2]>,
    /// From the top left corner of the picture.
    pub uvs: Vec<[f32; 2]>,
    /// Red, green, blue and alpha as on the screen, from 0 to 1.
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

/// A corner of a triangle: its place, its place in the picture and its color.
type Corner = [f32; 8];

impl Piece {
    fn corner(&self, at: u32) -> Corner {
        let at = at as usize;
        let ([x, y], [u, v]) = (self.positions[at], self.uvs[at]);
        let [r, g, b, a] = self.colors[at];
        [x, y, u, v, r, g, b, a]
    }

    /// The part of the piece between two corners.
    fn cut(&self, min: [f32; 2], max: [f32; 2]) -> Self {
        let mut out = Self {
            picture: self.picture.clone(),
            positions: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
        };
        for triangle in self.indices.as_chunks::<3>().0 {
            let mut shape: Vec<Corner> = triangle.iter().map(|i| self.corner(*i)).collect();
            for (axis, edge, side) in [
                (0, min[0], 1.0),
                (0, max[0], -1.0),
                (1, min[1], 1.0),
                (1, max[1], -1.0),
            ] {
                let depth = |c: &Corner| (c[axis] - edge) * side;
                let mut rest = Vec::with_capacity(shape.len() + 1);
                for (at, to) in shape.iter().enumerate() {
                    let from = &shape[(at + shape.len() - 1) % shape.len()];
                    let (a, b) = (depth(from), depth(to));
                    if (a < 0.0) != (b < 0.0) {
                        let part = a / (a - b);
                        rest.push(std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part));
                    }
                    if b >= 0.0 {
                        rest.push(*to);
                    }
                }
                shape = rest;
            }
            let first = out.positions.len() as u32;
            for [x, y, u, v, r, g, b, a] in &shape {
                out.positions.push([*x, *y]);
                out.uvs.push([*u, *v]);
                out.colors.push([*r, *g, *b, *a]);
            }
            for at in 2..shape.len() as u32 {
                (out.indices).extend([first, first + at - 1, first + at]);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub action: Action,
}

impl Area {
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        (self.min[0]..=self.max[0]).contains(&x) && (self.min[1]..=self.max[1]).contains(&y)
    }
}

/// A slider of a presentation on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rail {
    pub overlay: usize,
    /// Where the bar begins and how long it is.
    pub from: f32,
    pub length: f32,
    /// Where it can be taken hold of.
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub bounds: [i64; 2],
}

impl Rail {
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        (self.min[0]..=self.max[0]).contains(&x) && (self.min[1]..=self.max[1]).contains(&y)
    }

    /// The value that the handle has where it is dragged to.
    pub fn value(&self, x: f32) -> i64 {
        let [low, high] = self.bounds;
        let part = ((x - self.from) / self.length.max(f32::EPSILON)).clamp(0.0, 1.0);
        low + (part * (high - low) as f32).round() as i64
    }
}

/// What was on a canvas before something that has to stay inside a frame.
pub struct Outside {
    pieces: Vec<Piece>,
    areas: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Canvas {
    pub pieces: Vec<Piece>,
    pub areas: Vec<Area>,
    /// The overlays of a presentation and the corners of what each of them
    /// draws, for the mouse.
    pub hovers: Vec<(usize, [f32; 2], [f32; 2])>,
    pub strips: Vec<Strip>,
    pub slides: Vec<Slide>,
    /// The sliders of a presentation, for dragging them.
    pub rails: Vec<Rail>,
    pub figures: Vec<Figure>,
    /// The words that were written, for tests.
    pub words: Vec<String>,
}

impl Canvas {
    /// What is drawn from now on stays between two corners, until
    /// [Canvas::leave].
    pub fn enter(&mut self) -> Outside {
        Outside {
            pieces: std::mem::take(&mut self.pieces),
            areas: self.areas.len(),
        }
    }

    pub fn leave(&mut self, outside: Outside, min: [f32; 2], max: [f32; 2]) {
        let drawn = std::mem::replace(&mut self.pieces, outside.pieces);
        let cut = drawn.iter().map(|piece| piece.cut(min, max));
        self.pieces.extend(cut.filter(|p| !p.indices.is_empty()));
        for area in &mut self.areas[outside.areas..] {
            for axis in 0..2 {
                area.min[axis] = area.min[axis].clamp(min[axis], max[axis]);
                area.max[axis] = area.max[axis].clamp(min[axis], max[axis]);
            }
        }
    }

    /// The topmost overlay at a point.
    pub fn overlay_at(&self, [x, y]: [f32; 2]) -> Option<usize> {
        let mut over = self.hovers.iter().rev();
        let found = over
            .find(|(_, min, max)| (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&y));
        found.map(|(id, ..)| *id)
    }

    /// How much has been drawn: pieces, and corners in the last one, which what
    /// comes next may join.
    pub fn mark(&self) -> [usize; 2] {
        let last = self.pieces.last().map_or(0, |p| p.positions.len());
        [self.pieces.len(), last]
    }

    /// Remembers that the overlay with this number is what has been drawn since
    /// the mark.
    pub fn hover(&mut self, id: usize, [pieces, corners]: [usize; 2]) {
        let joined = pieces.checked_sub(1).and_then(|i| self.pieces.get(i));
        let joined = joined.into_iter().flat_map(|p| &p.positions[corners..]);
        let new = self.pieces.iter().skip(pieces).flat_map(|p| &p.positions);
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for corner in joined.chain(new) {
            for axis in 0..2 {
                min[axis] = min[axis].min(corner[axis]);
                max[axis] = max[axis].max(corner[axis]);
            }
        }
        if min[0] <= max[0] {
            self.hovers.push((id, min, max));
        }
    }

    /// Turns the last piece around, left to right, between two edges.
    pub fn mirror(&mut self, left: f32, right: f32) {
        if let Some(piece) = self.pieces.last_mut() {
            for [x, _] in &mut piece.positions {
                *x = left + right - *x;
            }
        }
    }

    /// Makes everything smaller around the middle of the screen, and leaves the
    /// rest black.
    pub fn shrink(&mut self, part: [f32; 2]) {
        const MIDDLE: [f32; 2] = [0.5, 0.375];
        let shrink = |point: &mut [f32; 2]| {
            for axis in 0..2 {
                point[axis] = MIDDLE[axis] + (point[axis] - MIDDLE[axis]) * part[axis];
            }
        };
        let drawn = std::mem::take(&mut self.pieces);
        self.rect([0.0; 2], [1.0, 0.75], [0.0, 0.0, 0.0, 1.0]);
        self.pieces.extend(drawn);
        let pieces = self.pieces.iter_mut().skip(1);
        (pieces.flat_map(|p| &mut p.positions)).for_each(shrink);
        for area in &mut self.areas {
            shrink(&mut area.min);
            shrink(&mut area.max);
        }
    }

    /// The piece that the next triangles of a picture go into.
    fn piece(&mut self, picture: Picture) -> &mut Piece {
        if (self.pieces.last()).is_none_or(|p| p.picture != picture) {
            self.pieces.push(Piece {
                picture,
                positions: Vec::new(),
                uvs: Vec::new(),
                colors: Vec::new(),
                indices: Vec::new(),
            });
        }
        let last = self.pieces.len() - 1;
        &mut self.pieces[last]
    }

    fn quad(
        &mut self,
        picture: Picture,
        [left, bottom]: [f32; 2],
        [right, top]: [f32; 2],
        [u0, v0, u1, v1]: [f32; 4],
        color: [f32; 4],
    ) {
        let piece = self.piece(picture);
        let at = piece.positions.len() as u32;
        piece
            .positions
            .extend([[left, bottom], [right, bottom], [right, top], [left, top]]);
        piece.uvs.extend([[u0, v1], [u1, v1], [u1, v0], [u0, v0]]);
        piece.colors.extend([color; 4]);
        piece.indices.extend([0, 1, 2, 0, 2, 3].map(|i| at + i));
    }

    pub fn rect(&mut self, min: [f32; 2], max: [f32; 2], color: [f32; 4]) {
        self.quad(Picture::Plain, min, max, [0.0; 4], color);
    }

    /// A small round spot.
    pub fn dot(&mut self, [x, y]: [f32; 2], radius: f32, color: [f32; 4]) {
        const SIDES: u32 = 10;
        let piece = self.piece(Picture::Plain);
        let first = piece.positions.len() as u32;
        for side in 0..SIDES {
            let (sin, cos) = (side as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            piece.positions.push([x + cos * radius, y + sin * radius]);
            piece.uvs.push([0.0; 2]);
            piece.colors.push(color);
        }
        for at in 2..SIDES {
            piece.indices.extend([first, first + at - 1, first + at]);
        }
    }

    pub fn area(&mut self, min: [f32; 2], max: [f32; 2], action: Action) {
        self.areas.push(Area { min, max, action });
    }

    /// One line, with its baseline at `y`.
    pub fn line(
        &mut self,
        font: &Font,
        line: &str,
        at: [f32; 2],
        scale: f32,
        align: Align,
        color: [f32; 4],
    ) {
        self.letters(font, line, at, [scale; 2], align, color);
    }

    /// The same with letters that are wider or narrower than usual.
    pub fn letters(
        &mut self,
        font: &Font,
        line: &str,
        [x, y]: [f32; 2],
        [wide, high]: [f32; 2],
        align: Align,
        color: [f32; 4],
    ) {
        let (across, up) = (text::unit(font, wide), text::unit(font, high));
        let dark = (color[0] + color[1] + color[2]) / 3.0 < 0.45;
        // The thin edges of dark letters keep more of their color there.
        let [r, g, b, a] = color;
        let color = if dark {
            [r * DYED, g * DYED, b * DYED, a]
        } else {
            color
        };
        let mut pen = x - match align {
            Align::Left => 0.0,
            Align::Center => text::width(font, line, wide) / 2.0,
            Align::Right => text::width(font, line, wide),
        };
        for character in line.chars().filter(|c| !links::is_mark(*c)) {
            let glyph = font.glyph(character);
            let (w, h) = (glyph.right - glyph.left, glyph.bottom - glyph.top);
            if w > 0.0 && h > 0.0 {
                // The letters touch in the atlas. A thin edge is left out, or
                // smoothing brings in a line of the neighbor.
                let edge = GLYPH_EDGE.min(w / 4.0).min(h / 4.0);
                let left = pen + (glyph.preshift + edge) * across;
                let top = y + (glyph.yadjust - edge) * up;
                self.quad(
                    Picture::Font { dark },
                    [left, top - (h - edge * 2.0) * up],
                    [left + (w - edge * 2.0) * across, top],
                    [
                        (glyph.left + edge) / font.width,
                        (glyph.top + edge) / font.height,
                        (glyph.right - edge) / font.width,
                        (glyph.bottom - edge) / font.height,
                    ],
                    color,
                );
            }
            pen += glyph.postshift * across;
        }
        if !line.is_empty() {
            self.words.push(links::plain(line));
        }
    }

    /// A whole texture, or the picture of a figure, between two corners.
    pub fn image(&mut self, picture: Picture, min: [f32; 2], max: [f32; 2]) {
        self.quad(picture, min, max, [0.0, 0.0, 1.0, 1.0], [1.0; 4]);
    }

    /// Someone who stands between two corners.
    pub fn figure(&mut self, who: i64, stance: Stance, min: [f32; 2], max: [f32; 2]) {
        /// The part of a portrait that fades away at its lower edge.
        const FADES: f32 = 0.09;
        if self.figures.len() == FIGURES {
            return;
        }
        let size = [max[0] - min[0], max[1] - min[1]];
        let picture = Picture::Figure(self.figures.len());
        if stance == Stance::Portrait {
            let edge = min[1] + size[1] * FADES;
            let (upper, lower) = ([0.0, 0.0, 1.0, 1.0 - FADES], [0.0, 1.0 - FADES, 1.0, 1.0]);
            self.quad(picture.clone(), [min[0], edge], max, upper, [1.0; 4]);
            self.quad(picture, min, [max[0], edge], lower, [1.0; 4]);
            // The corners of the lower part are the last four.
            if let Some(piece) = self.pieces.last_mut() {
                let at = piece.colors.len() - 4;
                for color in &mut piece.colors[at..at + 2] {
                    color[3] = 0.0;
                }
            }
        } else {
            self.image(picture, min, max);
        }
        self.figures.push(Figure { who, stance, size });
    }

    /// A mesh seen from the front that fills the place between two corners.
    pub fn fill(&mut self, mesh: &brf::Mesh, min: [f32; 2], max: [f32; 2], alpha: f32) {
        let ([x0, y0], [x1, y1]) = bounds(mesh, [0.0; 2], [1.0; 2]);
        let size = [
            (max[0] - min[0]) / (x1 - x0).max(1e-6),
            (max[1] - min[1]) / (y1 - y0).max(1e-6),
        ];
        let at = [min[0] - x0 * size[0], min[1] - y0 * size[1]];
        self.mesh(mesh, at, size, alpha);
    }

    /// A mesh seen from the front, scaled around its origin and moved there.
    pub fn mesh(&mut self, mesh: &brf::Mesh, at: [f32; 2], size: [f32; 2], alpha: f32) {
        self.turned(mesh, at, size, 0.0, [1.0, 1.0, 1.0, alpha]);
    }

    /// The same, turned by degrees around its origin, counterclockwise, and
    /// with its colors multiplied by one.
    pub fn turned(
        &mut self,
        mesh: &brf::Mesh,
        at: [f32; 2],
        size: [f32; 2],
        turn: f32,
        [red, green, blue, alpha]: [f32; 4],
    ) {
        let (sin, cos) = turn.to_radians().sin_cos();
        let count = mesh.vertices.len() as u32;
        if mesh.triangles.iter().flatten().any(|&i| i >= count) {
            return;
        }
        let up = upward(mesh);
        let piece = self.piece(Picture::Material(mesh.material.clone()));
        let first = piece.positions.len() as u32;
        for vertex in &mesh.vertices {
            let Some(position) = mesh.positions.get(vertex.position as usize) else {
                piece.positions.push(at);
                piece.uvs.push([0.0; 2]);
                piece.colors.push([0.0; 4]);
                continue;
            };
            let [x, y] = [position[0] * size[0], position[up] * size[1]];
            piece
                .positions
                .push([at[0] + x * cos - y * sin, at[1] + x * sin + y * cos]);
            piece.uvs.push([vertex.uv[0], 1.0 - vertex.uv[1]]);
            let [b, g, r, a] = vertex.color.to_le_bytes().map(|c| f32::from(c) / 255.0);
            piece.colors.push([r * red, g * green, b * blue, a * alpha]);
        }
        let indices = mesh.triangles.iter().flatten().map(|&i| first + i);
        piece.indices.extend(indices);
    }

    /// A round thing that lies on the ground, turned and seen from as steep as
    /// the ground is. Its axes are those of the original, with z up.
    pub fn dial(&mut self, mesh: &brf::Mesh, [x, y]: [f32; 2], size: f32, [turn, pitch]: [f32; 2]) {
        const LIGHT: [f32; 3] = [-0.35, -0.25, 0.9];
        let ((sin, cos), (steep, flat)) = (turn.sin_cos(), pitch.sin_cos());
        let around = |[x, y, z]: [f32; 3]| [x * cos + y * sin, y * cos - x * sin, z];
        // Across, up, and how near it is.
        let seen = |p: [f32; 3]| {
            let [x, y, z] = around(p);
            [
                x * size,
                (y * steep + z * flat) * size,
                z * steep - y * flat,
            ]
        };
        let corner = |i: u32| {
            let vertex = mesh.vertices.get(i as usize)?;
            Some((vertex, *mesh.positions.get(vertex.position as usize)?))
        };
        let mut faces: Vec<_> = (mesh.triangles.iter())
            .filter_map(|t| Some([corner(t[0])?, corner(t[1])?, corner(t[2])?]))
            .collect();
        let near = |face: &[(&brf::Vertex, [f32; 3]); 3]| {
            face.iter().map(|(_, p)| seen(*p)[2]).sum::<f32>()
        };
        faces.sort_by(|a, b| near(a).total_cmp(&near(b)));
        let piece = self.piece(Picture::Material(mesh.material.clone()));
        for (vertex, position) in faces.into_iter().flatten() {
            let [across, up, _] = seen(position);
            let normal = around(vertex.normal);
            let light: f32 = (0..3).map(|i| normal[i] * LIGHT[i]).sum();
            let light = 0.45 + 0.6 * light.max(0.0);
            piece.indices.push(piece.positions.len() as u32);
            piece.positions.push([x + across, y + up]);
            piece.uvs.push([vertex.uv[0], 1.0 - vertex.uv[1]]);
            piece.colors.push([light, light, light, 1.0]);
        }
    }

    /// A model of the world as a little picture between two corners. Models have
    /// no order on a flat canvas, so the triangles are sorted by their depth.
    pub fn icon(&mut self, parts: &[&brf::Mesh], lie: Lie, min: [f32; 2], max: [f32; 2]) {
        let points = || parts.iter().flat_map(|m| &m.positions);
        let low: [f32; 3] =
            std::array::from_fn(|i| points().map(|p| p[i]).fold(f32::MAX, f32::min));
        let high: [f32; 3] =
            std::array::from_fn(|i| points().map(|p| p[i]).fold(f32::MIN, f32::max));
        let extent: [f32; 3] = std::array::from_fn(|i| (high[i] - low[i]).max(1e-4));
        if extent.iter().any(|e| !e.is_finite()) {
            return;
        }
        // Seen along the thinnest side, with z or else y up.
        let depth = (0..3)
            .min_by(|a, b| extent[*a].total_cmp(&extent[*b]))
            .unwrap_or(1);
        let (across, up) = match depth {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        // Weapons lie along y, and their points are where it is highest.
        let along = if across == 1 { 0.0 } else { 90.0 };
        let angle: f32 = match lie {
            Lie::Upright => 0.0,
            Lie::Blade => 45.0 - along,
            Lie::Arrow => 135.0 - along,
            Lie::Crossbow => 225.0 - along,
        };
        let (sin, cos) = angle.to_radians().sin_cos();
        let turn = |p: &[f32; 3]| {
            let x = p[across] - (low[across] + high[across]) / 2.0;
            let y = p[up] - (low[up] + high[up]) / 2.0;
            [x * cos - y * sin, x * sin + y * cos]
        };
        let reach = points().map(turn).fold([1e-4f32; 2], |r, p| {
            [r[0].max(p[0].abs()), r[1].max(p[1].abs())]
        });
        let half = [(max[0] - min[0]) / 2.0, (max[1] - min[1]) / 2.0];
        let scale = (half[0] / reach[0]).min(half[1] / reach[1]);
        let middle = [min[0] + half[0], min[1] + half[1]];
        for mesh in parts {
            let corner = |i: u32| {
                let vertex = mesh.vertices.get(i as usize)?;
                Some((vertex, mesh.positions.get(vertex.position as usize)?))
            };
            let mut triangles: Vec<(f32, [u32; 3])> = (mesh.triangles.iter())
                .filter_map(|t| {
                    let far = t
                        .iter()
                        .map(|i| Some(corner(*i)?.1[depth]))
                        .sum::<Option<f32>>();
                    Some((far?, *t))
                })
                .collect();
            // The front of people and their clothes looks along y.
            let front = if depth == 1 { 1.0 } else { -1.0 };
            triangles.sort_by(|a, b| (a.0 * front).total_cmp(&(b.0 * front)));
            let piece = self.piece(Picture::Material(mesh.material.clone()));
            for (vertex, position) in
                (triangles.iter().flat_map(|(_, t)| t)).filter_map(|i| corner(*i))
            {
                let [x, y] = turn(position);
                piece.indices.push(piece.positions.len() as u32);
                piece
                    .positions
                    .push([middle[0] + x * scale, middle[1] + y * scale]);
                piece.uvs.push([vertex.uv[0], 1.0 - vertex.uv[1]]);
                let facing = vertex.normal[depth] * front * 0.6 + vertex.normal[up] * 0.4;
                let light = 0.65 + 0.35 * facing;
                piece.colors.push([light, light, light, 1.0]);
            }
        }
    }

    /// The action under a point. What was drawn later is on top.
    pub fn at(&self, point: [f32; 2]) -> Option<Area> {
        self.areas.iter().rev().find(|a| a.contains(point)).copied()
    }
}

/// Which axis of a mesh goes up on the screen. Interface meshes are flat in x
/// and y; banners and other things of the world stand along z.
fn upward(mesh: &brf::Mesh) -> usize {
    let extent = |axis: usize| {
        let values = mesh.positions.iter().map(|p| p[axis]);
        values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
    };
    if extent(2) > extent(1) { 2 } else { 1 }
}

/// The corners of a mesh, scaled and placed.
pub(crate) fn bounds(mesh: &brf::Mesh, at: [f32; 2], size: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    let mut min = [f32::MAX; 2];
    let mut max = [f32::MIN; 2];
    let up = upward(mesh);
    for position in &mesh.positions {
        for axis in 0..2 {
            let value = at[axis] + position[[0, up][axis]] * size[axis];
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mouse_finds_the_overlay_on_top() {
        let mut canvas = Canvas::default();
        for (id, min) in [(3, [0.1, 0.1]), (5, [0.2, 0.2])] {
            let before = canvas.mark();
            canvas.rect(min, [min[0] + 0.2, min[1] + 0.2], [1.0; 4]);
            canvas.hover(id, before);
        }
        // An overlay that draws nothing cannot be found.
        canvas.hover(7, canvas.mark());
        assert_eq!(canvas.overlay_at([0.15, 0.15]), Some(3));
        assert_eq!(canvas.overlay_at([0.25, 0.25]), Some(5));
        assert_eq!(canvas.overlay_at([0.5, 0.5]), None);
    }

    #[test]
    fn what_is_in_a_frame_stays_there() {
        let mut canvas = Canvas::default();
        canvas.rect([0.0; 2], [1.0; 2], [1.0; 4]);
        let outside = canvas.enter();
        canvas.rect([0.5, 0.5], [3.0, 2.0], [1.0; 4]);
        canvas.rect([5.0, 5.0], [6.0, 6.0], [1.0; 4]);
        canvas.area([0.5, 0.5], [3.0, 2.0], Action::Continue);
        canvas.leave(outside, [0.0; 2], [1.0; 2]);
        assert_eq!(canvas.pieces.len(), 2);
        let positions = &canvas.pieces[1].positions;
        assert!(positions.iter().flatten().all(|v| (0.5..=1.0).contains(v)));
        assert!(positions.contains(&[1.0, 1.0]));
        assert_eq!(canvas.areas[0].max, [1.0, 1.0]);
    }
}
