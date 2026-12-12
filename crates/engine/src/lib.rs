//! Eternal Tide's endless-map engine: what a map shows at the drone's scale, worked out as plain arrays for a host
//! (Blender, Godot) to draw.
//!
//! - [`bars`]: a floor level's bars, each tile's share of its motif as polygons of map points.
//! - [`below`]: the point of a mesh's surface nearest a point: its face, lattice point, normal and height.
//! - [`cells`]: a square or triangle map's cells near a point at one of its levels: what its floor's bars stand on.
//! - [`centers`]: the point below as each face near it sees it, exactly: what a deep level's tiles are kept round.
//! - [`chart`]: the shape a mesh's faces stand for (bilinear patches), in floats and exactly.
//! - [`faces`]: a labeled mesh's faces as a substitution map's levels see them: each one's frame, tiles and ball.
//! - [`floor`]: a surface map's plain floor near the camera, face by face, its bulging cells split near it.
//! - [`giant`]: a giant level's 3D pieces on a mesh's lattice, what each stands on worked out exactly, then cut to the
//!   window round the camera.
//! - [`kept`]: a substitution map's level as it's kept between builds: its faces' roots, its tiles and their places,
//!   level 0 from the faces, each level below from its parent, trimmed and re-rooted.
//! - [`keep`]: which of a level's tiles are near the drone, shallow (by map places) and deep (exactly, a face at a time).
//! - [`near`]: a level's corners and edges near a point, each corner once however many tiles and faces have it: what the
//!   frames' pieces stand on.
//! - [`layout`]: the 3D frames' pieces laid out on a level's lattice points: posts and beams, their frames and sizes.
//! - [`level`]: a level's tiles near the drone as arrays, and the next level's from them.
//! - [`mandelbrot`]: a Mandelbrot floor's exact numbers: where it is in the complex plane, reference orbits in fixed
//!   point and the search for a longer-lived one, the skip-ahead tables made from one.
//! - [`levels`]: a substitution map's kept levels: each cut from the one above it once, shared by the tick and the builds.
//! - [`mesh`]: a mesh's lattice near a point, face by face: what a surface map's frames stand on.
//! - [`mesh_giants`]: a surface map's giant frames levels: the pieces reaching a window round the camera, exactly.
//! - [`mesh_pieces`]: a surface map's frames level built round a lattice point: its lattice, pieces and place.
//! - [`motif`]: the floors' motifs: a rule's tiles (or a lattice's cells) painted with bars, strapwork cut at its
//!   crossings, laid out as the floor builds take them.
//! - [`numbers`]: exact numbers (the tilings' rings, exact points) and their way back to floats.
//! - [`patch`]: polynomial patches, the pieces of a smooth chart's faces: their values, steps and nearest points.
//! - [`pieces`]: the 3D parts' giant pieces, each worked out for the camera (in floats or exactly) and cut to a window
//!   round it.
//! - [`planet`]: a planet's image under a sphere map's motif: its tile pyramid's geometry, the motif level the plans
//!   hand over at, the tiles a view needs, which tile is in which of the atlas's slots and the shader's page table.
//! - [`rule`]: substitution rules (Penrose's rhombs, Darb-i Imam's girih tiles), as data and their tables.
//! - [`rule_giants`]: a substitution map's giant levels' answers: which bar of a level too big to draw the point below is in,
//!   and how far it is from their edges.
//! - [`settle`]: a floor's tick in flight, its decisions: what to write, recolor, ask for, let go and cancel.
//! - [`fractal`]: an endless digit fractal (a Sierpinski tetrahedron, Cantor dust) filling space: its cells kept by
//!   their digits at an exact anchor, what each draws for the eye, the closest point on that, the levels built round
//!   the eye and how a loop or a recenter relabels them, and the anchor's loops and made-up digits.
//! - [`frames`]: the 3D frames' builds due in a tick: which levels, out to how far, round where, at what priority.
//! - [`inside`]: which of a level's bars a point is in, and how far from their edges (the giant levels' tint).
//! - [`smooth`]: a smooth chart's points in floats: regular faces' patches, irregular faces' trees walked down to the
//!   piece that holds a point, and points past a face's sides.
//! - [`solids`]: the frames' pieces as solids: their faces, and the measures the lay-out and the giant levels take.
//! - [`sphere_chart`]: the sphere maps' conformal charts (Rančić's cube, the conformal icosahedron) at an exact anchor:
//!   offsets to the sphere and back with no cancellation at any depth, the domain's walls and folds.
//! - [`sphere_exact`]: the cube's points placed on the sphere with as many digits as a depth needs, in decimal
//!   arithmetic that is Python's to the last digit: what a giant level's pieces next to the drone stand on.
//! - [`sphere_world`]: a cube sphere map's world (its anchor, fold and charts kept) and placement: the surface's
//!   offsets, heights and ray hits from the anchor, the nearest lattice point, recenters, dives and climbs.
//! - [`sphere_giants`]: the cube sphere map's giant frames levels: the pieces reaching a window round the camera, in floats
//!   or with digits, and cut to it.
//! - [`sphere_pieces`]: the cube sphere map's 3D frames level built round a lattice point: the cube's lattice walked and
//!   placed on the sphere, the pieces laid out on it, and the point's place in the map (decimals where floats can't).
//! - [`sphere_sierpinski`]: the sphere maps' Sierpinski motifs (the cube's carpet, the icosahedron's gasket): each
//!   level's cell at the anchor exactly, its rows for a shader, and the views that are one color whole.
//! - [`sphere_world`]: a cube sphere map's world (N, its anchor, rho) and what's placed on it: the surface under a
//!   point, rays, the nearest lattice point, the anchor's moves, the cube's points on the sphere.
//! - [`sphere_plan`]: what the sphere floor's shader is given for a cube sphere map: the stars' cells at the anchor
//!   and whether a level is one color over the view, which levels a frame draws of any motif (the stars, the carpet:
//!   [`sphere_plan::Motif`]), and the rows of its two uniform buffers.
//! - [`sphere_ico`]: an icosahedron sphere map's world, stars and plan, as the cube's three are: the lattice anchor on a
//!   face, the nearest lattice point, the rosettes' levels, the plan of either motif (the stars, the gasket), and the
//!   rows of its two uniform buffers.
//!   face, the nearest lattice point, the rosettes' levels, and the rows of its two uniform buffers.
//! - [`sphere_ico_pieces`]: the icosahedron sphere map's 3D frames level built round a lattice point: its 20 triangles
//!   walked, points placed from their weights through the chart's walls, in floats or decimals, the pieces laid out.
//! - [`sphere_ico_giants`]: the icosahedron sphere map's giant frames levels, as the cube's: the pieces reaching a window
//!   round the camera, in floats or with digits in the placer's folded frame (the fold's turn applied to the camera and the
//!   faces only), and cut to it.
//! - [`sub_floor`]: a substitution map's floor level built in one call: its tiles from the kept levels, trimmed and
//!   re-rooted, their bars, cut near the camera, and the record of what it was built for.
//! - [`sub_giants`]: a substitution map's giant frames levels: the pieces reaching a window round the camera, worked out
//!   for it (in floats where they're enough, exactly past that) and cut to it.
//! - [`sub_pieces`]: a substitution map's frames level built in one call: its tiles from the kept levels, the corners and
//!   edges near the drone, the posts and beams laid out on them, round the lattice point below.
//! - [`sub_tick`]: a substitution map's floor kept from tick to tick: the tick measured with the rule's levels, the kept
//!   levels and giant levels' edge and tint it reads, and the builds it asks for registered with the kept levels.
//! - [`tiling`]: convex polygons kept as padded corner arrays, and cut near the camera for depth precision.
//! - [`view`]: which of a frames level's pieces are shown: near the point below the camera, or in its view.
//!
//! Nothing here panics on bad numbers (NaN and infinity flow through as they would in the math), and the shapes of
//! the arrays are checked by the functions that take them, because a panic must never cross into the host.

#![forbid(unsafe_code)]

pub mod bars;
pub mod below;
pub mod cell_floor;
pub mod cells;
pub mod centers;
pub mod chart;
pub mod closest;
pub mod faces;
pub mod floor;
pub mod fractal;
pub mod frames;
pub mod giants;
pub mod ground;
pub mod giant;
pub mod inside;
pub mod hash;
pub mod keep;
pub mod kept;
pub mod levels;
pub mod layout;
pub mod level;
pub mod mandelbrot;
pub mod mesh;
pub mod mesh_giants;
pub mod mesh_pieces;
pub mod motif;
pub mod motion;
pub mod near;
pub mod numbers;
pub mod patch;
pub mod pieces;
pub mod planet;
pub mod records;
pub mod rule;
pub mod rule_giants;
pub mod settle;
pub mod tick;
pub mod smooth;
pub mod solids;
pub mod sphere_chart;
pub mod sphere_exact;
pub mod sphere_giants;
pub mod sphere_ico;
pub mod sphere_ico_giants;
pub mod sphere_ico_pieces;
pub mod sphere_pieces;
pub mod sphere_plan;
pub mod sphere_sierpinski;
pub mod sphere_world;
pub mod sub_floor;
pub mod sub_giants;
pub mod sub_ground;
pub mod sub_pieces;
pub mod sub_tick;
pub mod subdivide;
pub mod supply;
pub mod supply_bounds;
pub mod tiling;
pub mod view;
