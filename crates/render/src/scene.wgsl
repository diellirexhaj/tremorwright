const NODES: u32 = 8u;
const MOVERS: u32 = 72u;
const PI: f32 = 3.14159265;

struct Moment {
    // While the sensor is read from top to bottom the machine moves on, so there are several moments in one picture.
    view: array<mat4x4f, 8>,
    movers: array<vec4f, 1728>,
};
struct Frame {
    back: mat4x4f,
    light_view: mat4x4f,
    eye: vec4f,
    // xyz direction to the light of this pass, w its share
    light: vec4f,
    light_colour: vec4f,
    // width, height, number of the pass, seed
    size: vec4f,
    // exploded, cut depth, x-ray, time for the glow
    look: vec4f,
    // moments used, share of the picture covered by them, lamp flicker: strength and angle
    roll: vec4f,
    // flicker: angle over the picture; how many passes were added before; brightness of the room; reflections
    more: vec4f,
    // what glows: bearing/part place xyz and radius
    glow: vec4f,
    glow_colour: vec4f,
};
struct Part {
    rest: array<vec4f, 3>,
    // xyz exploded, w seed
    apart: vec4f,
    // half size of a label, glow weight
    size: vec4f,
    // made, mover, label, flags: 1 shell, 2 room
    info: vec4u,
};

@group(0) @binding(0) var<storage, read> F: Frame;
@group(0) @binding(1) var<storage, read> M: Moment;
@group(0) @binding(2) var<storage, read> parts: array<Part>;
@group(0) @binding(3) var labels: texture_2d_array<f32>;
@group(0) @binding(4) var smooth_sampler: sampler;

struct Out {
    @builtin(position) at: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) local: vec3f,
    @location(3) @interpolate(flat) id: u32,
};

fn placed(rows: array<vec4f, 3>, p: vec4f) -> vec3f { return vec3f(dot(rows[0], p), dot(rows[1], p), dot(rows[2], p)); }
fn mover(m: u32, node: u32) -> array<vec4f, 3> {
    let i = (m * NODES + node) * 3u;
    return array<vec4f, 3>(M.movers[i], M.movers[i + 1u], M.movers[i + 2u]);
}

struct Moved { p: vec3f, n: vec3f };
fn moved(part: Part, node: u32, p: vec3f, n: vec3f, flex: f32) -> Moved {
    let rest = placed(part.rest, vec4f(p, 1.0));
    let rn = placed(part.rest, vec4f(n, 0.0));
    let m = mover(part.info.y, node);
    let apart = part.apart.xyz * F.look.x;
    var o: Moved;
    // Taken apart first, then it goes with its body, so that shafts keep turning around their own axis
    let a = placed(m, vec4f(rest, 1.0)) + apart;
    o.p = mix(a, rest + apart, flex);
    o.n = normalize(placed(m, vec4f(rn, 0.0)));
    return o;
}

@vertex
fn vs(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) flex: f32, @builtin(instance_index) id: u32) -> Out {
    let part = parts[id];
    var o: Out;
    var w = moved(part, 0u, p, n.xyz, flex);
    var clip = M.view[0] * vec4f(w.p, 1.0);
    let used = u32(F.roll.x);
    if (used > 1u) {
        let y = clamp(0.5 - 0.5 * clip.y / clip.w, 0.0, 1.0);
        let t = y * f32(used - 1u);
        let k = min(u32(t), used - 2u);
        let f = t - f32(k);
        let a = moved(part, k, p, n.xyz, flex);
        let b = moved(part, k + 1u, p, n.xyz, flex);
        w.p = mix(a.p, b.p, f);
        w.n = normalize(mix(a.n, b.n, f));
        clip = mix(M.view[k] * vec4f(a.p, 1.0), M.view[k + 1u] * vec4f(b.p, 1.0), f);
    }
    // A shift smaller than a pixel smooths the edges over the passes
    clip = vec4f(clip.xy + vec2f(F.eye.w, F.glow_colour.w) * clip.w, clip.zw);
    o.at = clip;
    o.world = w.p;
    o.normal = w.n;
    o.local = p;
    o.id = id;
    return o;
}

fn hash2(p: vec2f) -> f32 {
    // Even over small areas, so that few passes look smooth
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}
fn hash3(p: vec3f) -> f32 {
    var q = fract(p * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn noise(p: vec3f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash3(i), hash3(i + vec3f(1.0, 0.0, 0.0)), u.x), mix(hash3(i + vec3f(0.0, 1.0, 0.0)), hash3(i + vec3f(1.0, 1.0, 0.0)), u.x), u.y);
    let b = mix(mix(hash3(i + vec3f(0.0, 0.0, 1.0)), hash3(i + vec3f(1.0, 0.0, 1.0)), u.x), mix(hash3(i + vec3f(0.0, 1.0, 1.0)), hash3(i + vec3f(1.0, 1.0, 1.0)), u.x), u.y);
    return mix(a, b, u.z);
}
fn cloud(p: vec3f) -> f32 { return 0.5 * noise(p) + 0.27 * noise(p * 2.1 + 7.0) + 0.15 * noise(p * 4.3 + 3.0) + 0.08 * noise(p * 8.7); }

// Is this point of a housing taken away?
fn gone(part: Part, world: vec3f, at: vec2f, front: f32) -> bool {
    // A name plate goes with the wall that it sits on.
    if (part.info.x == 16u && part.info.y >= 2u && part.info.y <= 4u && world.z > F.look.y) { return true; }
    if ((part.info.w & 1u) == 0u && part.info.x != 15u) { return false; }
    let h = fract(hash2(at) + F.size.z * 0.41421356 + f32(part.info.y) * 0.37);
    if (part.info.x == 15u) { return h > 0.22 + 0.5 * pow(1.0 - front, 3.0); }
    if (world.z > F.look.y) { return true; }
    if (F.look.z > 0.0) {
        let solid = mix(1.0, 0.07 + 0.75 * pow(1.0 - front, 2.5), F.look.z);
        return h > solid;
    }
    return false;
}

@vertex
fn vs_shadow(@location(0) p: vec3f, @location(1) n: vec4f, @location(2) flex: f32, @builtin(instance_index) id: u32) -> Out {
    var o: Out;
    var w = moved(parts[id], 0u, p, n.xyz, flex);
    let used = u32(F.roll.x);
    if (used > 1u) {
        // The shadow belongs to the moment in which its line of the picture is read.
        let clip = M.view[0] * vec4f(w.p, 1.0);
        let t = clamp(0.5 - 0.5 * clip.y / max(clip.w, 0.01), 0.0, 1.0) * f32(used - 1u);
        let k = min(u32(t), used - 2u);
        w.p = mix(moved(parts[id], k, p, n.xyz, flex).p, moved(parts[id], k + 1u, p, n.xyz, flex).p, t - f32(k));
    }
    o.at = F.light_view * vec4f(w.p, 1.0);
    o.world = w.p;
    o.normal = w.n;
    o.local = p;
    o.id = id;
    return o;
}
@fragment
fn fs_shadow(i: Out) {
    if (gone(parts[i.id], i.world, i.at.xy, 0.8)) { discard; }
}

struct Surface { colour: vec3f, rough: f32, metal: f32, bump: f32, scale: f32, emit: f32 };

// Dust and dirt go with the part. If they stayed in the room, a moving part would seem to stand still.
fn paint(c: vec3f, p: vec3f, up: f32) -> Surface {
    var s: Surface;
    let dirt = smoothstep(0.42, 0.75, cloud(p * 26.0));
    let dust = smoothstep(0.5, 1.0, up) * (0.35 + 0.65 * cloud(p * 42.0));
    let chips = smoothstep(0.765, 0.80, cloud(p * 95.0 + 11.0));
    let speck = noise(p * 700.0);
    s.colour = c * (0.90 + 0.18 * speck) * mix(1.0, 0.62, dirt * 0.7);
    s.colour = mix(s.colour, vec3f(0.33, 0.30, 0.26), dust * 0.30);
    s.colour = mix(s.colour, vec3f(0.36, 0.35, 0.34), chips * 0.75);
    s.rough = 0.36 + 0.25 * dirt + 0.35 * dust + 0.1 * speck;
    s.metal = chips * 0.6;
    s.bump = 0.35;
    s.scale = 520.0;
    return s;
}

fn metal(c: vec3f, rough: f32, p: vec3f) -> Surface {
    var s: Surface;
    let m = cloud(p * 60.0);
    s.colour = c * (0.80 + 0.32 * m);
    s.rough = rough * (0.75 + 0.6 * m);
    s.metal = 1.0;
    s.bump = 0.12;
    s.scale = 900.0;
    return s;
}

fn surface(part: Part, local: vec3f, w: vec3f, up: f32) -> Surface {
    let p = local + part.apart.www * 3.7;
    switch (part.info.x) {
        case 0u: { return paint(vec3f(0.020, 0.105, 0.235), p, up); }
        case 1u: { return paint(vec3f(0.40, 0.42, 0.41), p, up); }
        case 2u: { return paint(vec3f(0.53, 0.105, 0.022), p, up); }
        case 3u: { return paint(vec3f(0.050, 0.056, 0.064), p, up); }
        case 4u: { return metal(vec3f(0.56, 0.57, 0.58), 0.20, p); }
        case 5u: {
            // Turned or ground: fine lines around the axis
            var s = metal(vec3f(0.60, 0.59, 0.57), 0.27, p);
            s.colour *= 0.88 + 0.22 * noise(vec3f(p.x * 1500.0, 3.0, 1.0));
            return s;
        }
        case 6u: { var s = metal(vec3f(0.93, 0.42, 0.20), 0.26, p); s.bump = 0.05; return s; }
        case 7u: { var s = metal(vec3f(0.36, 0.37, 0.40), 0.38, p); s.colour *= 0.75 + 0.5 * fract(part.apart.w * 17.0); return s; }
        case 8u: { return metal(vec3f(0.86, 0.61, 0.25), 0.27, p); }
        case 9u: { return Surface(vec3f(0.021) * (0.8 + 0.5 * cloud(p * 80.0)), 0.62, 0.0, 0.3, 600.0, 0.0); }
        case 10u: { var s = metal(vec3f(0.62, 0.62, 0.58), 0.33, p); s.colour = mix(s.colour, vec3f(0.36, 0.17, 0.07), smoothstep(0.62, 0.80, cloud(p * 130.0)) * 0.6); return s; }
        case 11u: {
            let c = cloud(w * 9.0);
            let grain = noise(w * 420.0) * 0.6 + noise(w * 160.0) * 0.4;
            let pit = smoothstep(0.80, 0.86, noise(w * 95.0));
            return Surface(vec3f(0.33, 0.32, 0.30) * (0.55 + 0.55 * c + 0.35 * grain) * (1.0 - 0.5 * pit), 0.85, 0.0, 0.8, 300.0, 0.0);
        }
        case 12u: {
            let c = cloud(w * vec3f(2.2, 1.0, 2.2));
            let fine = noise(w * 230.0);
            let stain = smoothstep(0.55, 0.72, cloud(w * 1.3 + 4.0));
            var col = vec3f(0.115, 0.125, 0.130) * (0.7 + 0.5 * c + 0.25 * fine) * (1.0 - 0.45 * stain);
            var rough = 0.30 + 0.35 * c;
            // Yellow line around the machine, worn
            let d = abs(max(abs(w.x) - 1.75, abs(w.z) - 1.02));
            let worn = smoothstep(0.30, 0.50, cloud(w * 14.0));
            let line = (1.0 - smoothstep(0.036, 0.040, d)) * worn;
            col = mix(col, vec3f(0.62, 0.40, 0.03) * (0.7 + 0.4 * fine), line);
            return Surface(col, rough, 0.0, 0.25, 160.0, 0.0);
        }
        case 13u: {
            // Painted blocks, darker below
            let row = floor(w.y / 0.20);
            let u = vec2f(fract(w.x / 0.40 + 0.5 * (row - 2.0 * floor(row * 0.5))) * 0.40, fract(w.y / 0.20) * 0.20);
            let j = min(min(u.x, 0.40 - u.x), min(u.y, 0.20 - u.y));
            let gap = 1.0 - smoothstep(0.002, 0.007, j);
            let c = cloud(w * 7.0);
            let fine = noise(w * 260.0);
            let low = smoothstep(1.205, 1.195, w.y);
            var col = mix(vec3f(0.36, 0.365, 0.35), vec3f(0.060, 0.120, 0.125), low);
            col *= (0.72 + 0.35 * c + 0.18 * fine) * (1.0 - 0.45 * gap);
            return Surface(col, 0.6, 0.0, 0.5, 210.0, 0.0);
        }
        case 14u: { return paint(vec3f(0.86, 0.44, 0.012), p, 0.0); }
        case 15u: { return Surface(vec3f(0.45, 0.30, 0.10), 0.05, 0.0, 0.0, 1.0, 0.0); }
        case 17u: { return metal(vec3f(0.78, 0.79, 0.80), 0.30, p); }
        case 18u: { return Surface(vec3f(0.62, 0.61, 0.57) * (0.9 + 0.2 * cloud(p * 70.0)), 0.42, 0.0, 0.1, 500.0, 0.0); }
        case 19u: { return Surface(vec3f(0.024, 0.024, 0.026), 0.36, 0.0, 0.1, 700.0, 0.0); }
        case 20u: { return paint(vec3f(0.070, 0.23, 0.13), p, up * 0.6); }
        case 21u: { return paint(vec3f(0.60, 0.020, 0.012), p, up); }
        default: { return Surface(vec3f(0.8), 0.45, 0.0, 0.0, 1.0, 0.0); }
    }
}

struct Buffers {
    // colour, roughness
    @location(0) colour: vec4f,
    // normal, metal
    @location(1) normal: vec4f,
    // glow
    @location(2) glow: vec4f,
};

@fragment
fn fs(i: Out, @builtin(front_facing) facing: bool) -> Buffers {
    let part = parts[i.id];
    let view = normalize(F.eye.xyz - i.world);
    var n = normalize(i.normal);
    let front = abs(dot(n, view));
    if (gone(part, i.world, i.at.xy, front)) { discard; }
    var o: Buffers;
    var s: Surface;
    if (!facing) {
        if (F.look.y < 1.0 && F.look.z == 0.0) { discard; }
        n = -n;
    }
    s = surface(part, i.local, i.world, n.y);
        if (part.info.x == 16u) {
            let u = vec2f(i.local.x / part.size.x, -i.local.y / part.size.y) * 0.5 + 0.5;
            let c = textureSampleLevel(labels, smooth_sampler, u, i32(part.info.z) - 1, 0.0);
            s.colour = c.rgb * (0.86 + 0.16 * cloud(i.local * 90.0));
            s.rough = 0.35;
            s.metal = 0.0;
        }
        if (s.bump > 0.0) {
            let q = i.local * s.scale;
            let e = 0.35;
            let h = noise(q);
            var g = vec3f(noise(q + vec3f(e, 0.0, 0.0)) - h, noise(q + vec3f(0.0, e, 0.0)) - h, noise(q + vec3f(0.0, 0.0, e)) - h);
            // Bumps that are smaller than a pixel only make noise
            let size = length(fwidth(i.local)) * s.scale;
            let keep = s.bump / (1.0 + size * size * 0.35);
            g = g - n * dot(g, n);
            n = normalize(n - g * keep);
        }
    o.colour = vec4f(s.colour, clamp(s.rough, 0.045, 1.0));
    o.normal = vec4f(n, s.metal);
    let near = part.size.z;
    let beat = 0.72 + 0.28 * sin(F.look.w * 4.0);
    let rim = 0.30 + 1.1 * pow(1.0 - abs(dot(normalize(i.normal), view)), 1.6);
    o.glow = vec4f(F.glow_colour.xyz * near * beat * rim, near);
    return o;
}

// Counts walls behind the cut: a back side without its front side means the cut runs through solid material there.
@fragment
fn fs_count(i: Out) {
    if (gone(parts[i.id], i.world, i.at.xy, 0.8)) { discard; }
}

@vertex
fn vs_cap(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}
struct Cap {
    @location(0) colour: vec4f,
    @location(1) normal: vec4f,
    @location(2) glow: vec4f,
    @builtin(frag_depth) depth: f32,
};
@fragment
fn fs_cap(@builtin(position) at: vec4f) -> Cap {
    let ndc = vec2f(at.x / F.size.x * 2.0 - 1.0 - F.eye.w, 1.0 - at.y / F.size.y * 2.0 - F.glow_colour.w);
    let far = F.back * vec4f(ndc, 0.9, 1.0);
    let ray = far.xyz / far.w - F.eye.xyz;
    let t = (F.look.y - F.eye.z) / ray.z;
    if (t <= 0.0) { discard; }
    let p = F.eye.xyz + ray * t;
    let c = M.view[0] * vec4f(p, 1.0);
    let line = 0.5 + 0.5 * sin((p.x + p.y) * 1400.0);
    var o: Cap;
    o.colour = vec4f(vec3f(0.60, 0.050, 0.026) * (0.80 + 0.25 * line), 0.42);
    o.normal = vec4f(0.0, 0.0, 1.0, 0.1);
    o.glow = vec4f(0.0);
    o.depth = c.z / c.w;
    return o;
}
