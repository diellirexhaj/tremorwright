// One light of many for each pass. After enough passes there are soft shadows, dark corners and real reflections.
const PI: f32 = 3.14159265;

struct Frame {
    back: mat4x4f,
    light_view: mat4x4f,
    eye: vec4f,
    light: vec4f,
    light_colour: vec4f,
    size: vec4f,
    look: vec4f,
    roll: vec4f,
    more: vec4f,
    glow: vec4f,
    glow_colour: vec4f,
};
@group(0) @binding(0) var<storage, read> F: Frame;
@group(0) @binding(1) var<storage, read> view: mat4x4f;
@group(1) @binding(0) var g_colour: texture_2d<f32>;
@group(1) @binding(1) var g_normal: texture_2d<f32>;
@group(1) @binding(2) var g_glow: texture_2d<f32>;
@group(1) @binding(3) var g_depth: texture_depth_2d;
@group(1) @binding(4) var shadow: texture_depth_2d;
@group(1) @binding(5) var compare: sampler_comparison;
@group(1) @binding(6) var before: texture_2d<f32>;
@group(1) @binding(7) var smooth_sampler: sampler;

@vertex
fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn hash2(p: vec2f) -> f32 { return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))); }

fn panel(d: vec3f, c: vec3f, u: vec3f, v: vec3f, edge: f32) -> f32 {
    // A glowing rectangle in the distance
    let n = normalize(cross(u, v));
    let k = dot(d, n) / dot(c, n);
    if (k <= 0.0) { return 0.0; }
    let p = d / k - c;
    let a = abs(vec2f(dot(p, u) / dot(u, u), dot(p, v) / dot(v, v)));
    let s = smoothstep(vec2f(1.0 + edge), vec2f(1.0 - edge), a);
    return s.x * s.y;
}

// The room as seen in shiny metal
fn room(d: vec3f, rough: f32) -> vec3f {
    let up = d.y * 0.5 + 0.5;
    var c = mix(vec3f(0.050, 0.052, 0.055), vec3f(0.30, 0.33, 0.37), smoothstep(0.30, 0.95, up));
    c = mix(c, vec3f(0.16, 0.15, 0.14), smoothstep(0.50, 0.40, up));
    let e = 0.10 + rough * 0.9;
    let g = 1.0 / (1.0 + 2.2 * rough);
    // Three rows of lamps above, a tall window on the left, a softer one on the right
    c += g * vec3f(5.6, 5.4, 5.0) * panel(d, vec3f(0.0, 2.6, 1.5), vec3f(3.2, 0.0, 0.0), vec3f(0.0, 0.0, 0.16), e);
    c += g * vec3f(4.2, 4.1, 3.9) * panel(d, vec3f(0.0, 2.6, 0.2), vec3f(3.2, 0.0, 0.0), vec3f(0.0, 0.0, 0.10), e);
    c += g * vec3f(2.6, 3.3, 4.4) * panel(d, vec3f(-4.0, 1.0, 2.0), vec3f(0.6, 0.0, 1.2), vec3f(0.0, 1.5, 0.0), e);
    c += g * vec3f(3.3, 2.3, 1.4) * panel(d, vec3f(4.0, 0.9, 2.6), vec3f(-0.5, 0.0, 0.7), vec3f(0.0, 1.1, 0.0), e);
    return c;
}

fn world_at(uv: vec2f, z: f32) -> vec3f {
    let p = F.back * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, z, 1.0);
    return p.xyz / p.w;
}

@fragment
fn shade(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let q = vec2i(at.xy);
    let old = textureLoad(before, q, 0);
    let z = textureLoad(g_depth, q, 0);
    let uv = at.xy / F.size.xy;
    let sum = select(vec4f(0.0), old, F.more.y > 0.5);
    if (z >= 1.0) { return sum + vec4f(vec3f(0.05, 0.055, 0.06) * F.more.z, 1.0); }
    let p = world_at(uv, z);
    let base = textureLoad(g_colour, q, 0);
    let nm = textureLoad(g_normal, q, 0);
    let glow = textureLoad(g_glow, q, 0);
    if (F.glow.x > 0.5) { return sum + vec4f(base.rgb, 1.0); }
    let n = normalize(nm.xyz);
    let v = normalize(F.eye.xyz - p);
    let metal = nm.w;
    let rough = base.w;
    let f0 = mix(vec3f(0.04), base.rgb, metal);
    let diffuse = base.rgb * (1.0 - metal);
    let nv = max(dot(n, v), 0.02);
    var c = vec3f(0.0);

    // The light of this pass, with its shadow
    let l = F.light.xyz;
    let nl = dot(n, l);
    if (nl > 0.0) {
        let s = F.light_view * vec4f(p + n * 0.0022 + l * 0.0010, 1.0);
        let suv = vec2f(s.x * 0.5 + 0.5, 0.5 - s.y * 0.5);
        var lit = textureSampleCompareLevel(shadow, compare, suv, s.z - 0.0006);
        let h = normalize(l + v);
        let a = max(rough * rough, 0.02);
        let nh = max(dot(n, h), 0.0);
        let d = nh * nh * (a * a - 1.0) + 1.0;
        let spec = a * a / (PI * d * d) * 0.25 / max(nl * nv * (1.0 - a * 0.5) + a * 0.5, 0.05);
        let fr = f0 + (1.0 - f0) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
        // Mirrors show the lamps through the reflection below, so only rough surfaces get the bright spot here.
        let gloss = smoothstep(0.25, 0.6, rough);
        c += (diffuse / PI + fr * min(spec, 8.0) * gloss * 0.6) * nl * lit * F.light_colour.rgb;
    }
    // A little light from the floor, less where the surface looks up
    c += diffuse * vec3f(0.055, 0.052, 0.048) * (0.6 - 0.4 * n.y);

    // Reflection: a direction by chance within the gloss, followed through the picture
    let r1 = fract(hash2(at.xy) + F.size.z * 0.75487767);
    let r2 = fract(hash2(at.yx + 17.3) + F.size.z * 0.56984029);
    let a = rough * rough;
    let ct = sqrt((1.0 - r1) / (1.0 + (a * a - 1.0) * r1));
    let st = sqrt(max(1.0 - ct * ct, 0.0));
    let side = normalize(cross(n, select(vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0), abs(n.y) > 0.9)));
    let h = normalize(side * st * cos(6.2831853 * r2) + cross(n, side) * st * sin(6.2831853 * r2) + n * ct);
    var r = reflect(-v, h);
    if (dot(r, n) < 0.0) { r = reflect(r, n); }
    var seen = room(r, rough * 0.5);
    // How open the sky is in that direction is only known for the shadow map: a cheap guess for corners
    if (F.more.w > 0.5 && rough < 0.75 && F.more.y > 0.5) {
        let far = 0.9;
        var hit = -1.0;
        var t = 0.004 + 0.004 * r1;
        for (var i = 0; i < 22; i++) {
            let w = p + n * 0.001 + r * t;
            let k = view * vec4f(w, 1.0);
            if (k.w <= 0.01) { break; }
            let u = vec2f(k.x / k.w * 0.5 + 0.5, 0.5 - k.y / k.w * 0.5);
            if (any(u < vec2f(0.0)) || any(u > vec2f(1.0))) { break; }
            let there = textureLoad(g_depth, vec2i(u * F.size.xy), 0);
            let d = distance(world_at(u, there), F.eye.xyz) - distance(w, F.eye.xyz);
            if (d < 0.0) {
                if (d > -0.05 - t * 0.25) { hit = 1.0; let e = textureSampleLevel(before, smooth_sampler, u, 0.0); seen = min(e.rgb / max(e.w, 1.0), vec3f(6.0)); }
                break;
            }
            t *= 1.30;
        }
    }
    let fr = f0 + (max(vec3f(1.0 - rough), f0) - f0) * pow(1.0 - nv, 5.0);
    c += seen * fr * F.more.z;
    // Lamps on the mains flicker, and the sensor sees it as stripes
    c *= 1.0 + F.roll.z * sin(F.roll.w + F.more.x * uv.y);
    c += glow.rgb;
    return sum + vec4f(c, 1.0);
}

@group(0) @binding(0) var total: texture_2d<f32>;
@group(0) @binding(1) var clamped: sampler;
@group(0) @binding(2) var<uniform> develop: vec4f;

fn curve(x: vec3f) -> vec3f {
    // Bright parts bend towards white like on film
    let a = x * (2.51 * x + 0.03);
    let b = x * (2.43 * x + 0.59) + 0.14;
    return clamp(a / b, vec3f(0.0), vec3f(1.0));
}

@fragment
fn finish(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let s = textureLoad(total, vec2i(at.xy), 0);
    var c = s.rgb / max(s.w, 1.0);
    let size = vec2f(textureDimensions(total));
    // Soft light around bright parts
    if (develop.y > 0.0) {
        var b = vec3f(0.0);
        var w = 0.0;
        for (var i = 0; i < 28; i++) {
            let k = f32(i) + 0.5;
            let r = sqrt(k / 28.0) * size.y * 0.045;
            let a = k * 2.3999632;
            let q = textureSampleLevel(total, clamped, (at.xy + r * vec2f(cos(a), sin(a))) / size, 0.0);
            let e = q.rgb / max(q.w, 1.0);
            let g = 1.0 / (1.0 + 3.0 * k / 28.0);
            b += max(e - 1.1, vec3f(0.0)) * g;
            w += g;
        }
        c += b / w * develop.y;
    }
    c = curve(c * develop.x);
    let v = at.xy / size - 0.5;
    c *= 1.0 - develop.z * dot(v, v);
    return vec4f(pow(c, vec3f(1.0 / 2.2)), 1.0);
}
