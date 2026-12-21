struct Globals {
    view_proj: mat4x4<f32>,
    // xyz: camera position, for telling front faces from back faces.
    eye: vec4<f32>,
    // For turning screen positions back into view directions (the sky).
    inv_view_proj: mat4x4<f32>,
    // Viewport width and height in pixels, pixels per point, unused.
    viewport: vec4<f32>,
    // The sky (linear colors): at the horizon, overhead, and the ground below the horizon.
    horizon: vec4<f32>,
    zenith: vec4<f32>,
    ground: vec4<f32>,
    // The drawing as the sun sees it (`woodsketch_view::shadow::sun_view_proj`), for looking a
    // point up in the shadow map.
    light_view_proj: mat4x4<f32>,
    // xyz: the direction sunlight travels, so it points down and away from the sun. w: 1 where
    // a shadow map has been drawn this frame, 0 where there is nothing to look up.
    sun: vec4<f32>,
    // x: how bright a face square to the sun is. y: how much of a face's color survives in
    // shadow. z: one texel of the shadow map. w: 1 where the sun lights the drawing at all.
    shading: vec4<f32>,
    // x: 1 where faces take each other's shadows. y: the depth bias a lookup is made with.
    shadow: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;

// The shadow map: what the sun can see. Bound by every pipeline that shades a face, with a
// one-texel stand-in where there are no shadows, so a pipeline never has to be rebuilt for the
// Shadows panel being switched on.
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;

/// How much of the sun reaches `world`: 1 in full light, 0 in full shadow, and the fractions
/// between at the edge of one.
///
/// Sampled nine times over a square of texels rather than once. A single lookup answers yes or
/// no per pixel, which draws the edge of every shadow as a staircase of shadow-map texels -- and
/// a shadow's edge is most of what anybody sees of it.
fn sunlight_reaching(world: vec3<f32>) -> f32 {
    if globals.sun.w < 0.5 {
        return 1.0;
    }
    let clip = globals.light_view_proj * vec4<f32>(world, 1.0);
    let ndc = clip.xyz / clip.w;
    // Outside what the sun was asked to look at, nothing is known, and the honest answer there
    // is sunlight: a drawing is lit unless something is shown to be in the way.
    if abs(ndc.x) > 1.0 || abs(ndc.y) > 1.0 || ndc.z < 0.0 || ndc.z > 1.0 {
        return 1.0;
    }
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let reference = ndc.z - globals.shadow.y;
    let texel = globals.shading.z;
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = uv + vec2<f32>(f32(x), f32(y)) * texel;
            // The Level form, because this is called from inside the `if`s above: the plain one
            // may only be called where every pixel in the group takes the same path.
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, at, reference);
        }
    }
    return lit / 9.0;
}

struct LineOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> LineOut {
    var out: LineOut;
    out.position = globals.view_proj * vec4<f32>(position, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}

struct FaceOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) front: vec4<f32>,
    @location(3) back: vec4<f32>,
};

@vertex
fn vs_face(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) front: vec4<f32>,
    @location(3) back: vec4<f32>,
) -> FaceOut {
    var out: FaceOut;
    out.position = globals.view_proj * vec4<f32>(position, 1.0);
    out.world = position;
    out.normal = normal;
    out.front = front;
    out.back = back;
    return out;
}

/// What a sunless drawing is shaded with: mostly ambient, with a soft headlight, like SketchUp's
/// default. A face is lit by how square it is to the viewer and by nothing else, which is why a
/// drawing without shadows reads as a diagram -- every face of a box the same, whichever way the
/// box is turned.
const AMBIENT: f32 = 0.55;

@fragment
fn fs_face(in: FaceOut) -> @location(0) vec4<f32> {
    let normal = normalize(in.normal);
    let view = normalize(in.world - globals.eye.xyz);
    let facing = dot(normal, view);
    // The normal points toward the viewer on the front side.
    let color = select(in.front, in.back, facing > 0.0);

    var shade = 0.78 + 0.22 * abs(facing);
    if globals.shading.w > 0.5 {
        // Whichever side of the face is being looked at is the side the light has to reach.
        let outward = select(normal, -normal, facing > 0.0);
        let square_on = max(dot(outward, -globals.sun.xyz), 0.0);
        // The shadow takes away the sun and leaves the ambient, rather than darkening the whole
        // of it: a face already turned away from the sun is as dark as it gets, and darkening it
        // again for standing in a shadow would make the shaded side of a box blacker than its
        // own shadow.
        let reaching = select(1.0, sunlight_reaching(in.world), globals.shadow.x > 0.5);
        shade = AMBIENT + (globals.shading.x - AMBIENT) * square_on * reaching;
    }
    return vec4<f32>(color.rgb * shade, color.a);
}

// The ground taking a shadow. The sky's ground is a color below the horizon rather than anything
// in the drawing, so there is nothing there for a shadow to land on: this is a plain rectangle at
// z = 0, covering what the shadow map covers, which paints *only* the shadow and leaves the rest
// of the ground alone. Drawn that way round so the ground still looks like the ground, and so
// nothing changes at all for a drawing with shadows off.
struct GroundOut {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_ground(@location(0) position: vec3<f32>) -> GroundOut {
    var out: GroundOut;
    out.position = globals.view_proj * vec4<f32>(position, 1.0);
    out.world = position;
    return out;
}

@fragment
fn fs_ground(in: GroundOut) -> @location(0) vec4<f32> {
    // The ground faces straight up, so how much sun it would catch is the sun's own height.
    let square_on = max(-globals.sun.z, 0.0);
    let shaded = (1.0 - sunlight_reaching(in.world)) * square_on;
    if shaded < 0.004 {
        discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, shaded * (1.0 - globals.shading.y));
}

// SketchUp-style sky: a gradient from pale at the horizon to light blue overhead (dusk colors in
// dark mode), and a plain ground below the horizon. Drawn first, as one triangle covering the screen.
struct SkyOut {
    @builtin(position) position: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyOut {
    let xy = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: SkyOut;
    out.position = vec4<f32>(xy, 1.0, 1.0);
    out.ndc = xy;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let far = globals.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - globals.eye.xyz);
    // Linear colors (the target is sRGB), light or dark.
    let horizon = globals.horizon.rgb;
    let zenith = globals.zenith.rgb;
    let ground = globals.ground.rgb;
    if dir.z < 0.0 {
        return vec4<f32>(ground, 1.0);
    }
    let t = pow(clamp(dir.z, 0.0, 1.0), 0.6);
    return vec4<f32>(mix(horizon, zenith, t), 1.0);
}

// Guides: dashed lines that faces can hide. Dashes are measured in screen pixels from the
// segment's start, so they look the same at any zoom. `dash` 0 draws solid (guide points).
struct DashedOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) start_px: vec2<f32>,
    @location(2) dash: f32,
};

@vertex
fn vs_dashed(
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) start: vec3<f32>,
    @location(3) dash: f32,
) -> DashedOut {
    var out: DashedOut;
    out.position = globals.view_proj * vec4<f32>(position, 1.0);
    let s = globals.view_proj * vec4<f32>(start, 1.0);
    let ndc = s.xy / s.w;
    out.start_px = vec2<f32>((ndc.x * 0.5 + 0.5) * globals.viewport.x, (0.5 - ndc.y * 0.5) * globals.viewport.y);
    out.color = color;
    out.dash = dash;
    return out;
}

@fragment
fn fs_dashed(in: DashedOut) -> @location(0) vec4<f32> {
    if in.dash > 0.5 {
        let period = 10.0 * globals.viewport.z;
        if fract(distance(in.position.xy, in.start_px) / period) > 0.6 {
            discard;
        }
    }
    return in.color;
}

// The drawing: each mesh in its own coordinates, drawn at placements (one per copy of a group or
// component), with how faded the copy is (outside the group being edited).
struct Placement {
    @location(4) c0: vec4<f32>,
    @location(5) c1: vec4<f32>,
    @location(6) c2: vec4<f32>,
    @location(7) c3: vec4<f32>,
    @location(8) fade: f32,
};

// Toward the background, as SketchUp fades what's outside the group being edited.
fn fade_to(color: vec4<f32>, fade: f32, amount: f32) -> vec4<f32> {
    return vec4<f32>(mix(color.rgb, vec3<f32>(0.955), amount * fade), color.a);
}

@vertex
fn vs_line_placed(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, p: Placement) -> LineOut {
    let m = mat4x4<f32>(p.c0, p.c1, p.c2, p.c3);
    var out: LineOut;
    out.position = globals.view_proj * m * vec4<f32>(position, 1.0);
    out.color = fade_to(color, p.fade, 0.55);
    return out;
}

@vertex
fn vs_face_placed(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) front: vec4<f32>,
    @location(3) back: vec4<f32>,
    p: Placement,
) -> FaceOut {
    let m = mat4x4<f32>(p.c0, p.c1, p.c2, p.c3);
    let world = m * vec4<f32>(position, 1.0);
    var out: FaceOut;
    out.position = globals.view_proj * world;
    out.world = world.xyz;
    out.normal = (m * vec4<f32>(normal, 0.0)).xyz;
    out.front = fade_to(front, p.fade, 0.7);
    out.back = fade_to(back, p.fade, 0.7);
    return out;
}

// The drawing seen from the sun, written into the shadow map: position and nothing else, no
// fragment shader, no color. Only the placed faces are drawn into it -- the loose lines and the
// selection tint are drawn over the picture rather than being part of it, and an edge throwing
// a shadow of its own is a SketchUp option deliberately not taken here (`docs/BACKLOG.md`).
@vertex
fn vs_shadow_placed(@location(0) position: vec3<f32>, p: Placement) -> @builtin(position) vec4<f32> {
    let m = mat4x4<f32>(p.c0, p.c1, p.c2, p.c3);
    return globals.light_view_proj * m * vec4<f32>(position, 1.0);
}

// A reference image: a picture drawn over a rectangle of the drawing's own geometry. The texture
// is sRGB, so the sample arrives linear, as everything else here is. Faded (the rectangle is
// outside the group being edited) it goes translucent rather than pale, so it reads as a ghost
// against a dark sky as well as a light one.
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var picture_sampler: sampler;

struct ImageOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) fade: f32,
}

@vertex
fn vs_image(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) fade: f32) -> ImageOut {
    var out: ImageOut;
    out.position = globals.view_proj * vec4<f32>(position, 1.0);
    out.uv = uv;
    out.fade = fade;
    return out;
}

@fragment
fn fs_image(in: ImageOut) -> @location(0) vec4<f32> {
    let color = textureSample(picture, picture_sampler, in.uv);
    return vec4<f32>(color.rgb, color.a * (1.0 - 0.65 * in.fade));
}
