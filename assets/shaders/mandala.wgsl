// Beat mandala shader — Julia set + kaleidoscopic folding with beat reactivity.
//
// Mapping: C x R3 x Z -> R4
//   C  = complex Julia parameter (uniform)
//   R3 = screen position (x, y) + per-layer rotation
//   Z  = layer index (encoded via hue_offset / alpha)
//   R4 = RGBA output
//
// Each full-screen quad receives its own MandalaParams uniform and
// composites additively via alpha blending. The beat_intensity uniform
// drives visual pulses synchronised to the music's BPM.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput

struct MandalaParams {
    c: vec2<f32>,          // Julia set parameter
    folds: f32,            // Kaleidoscope fold count
    time: f32,             // Animation time (seconds)
    hue_offset: f32,       // Per-layer colour rotation [0,1]
    alpha: f32,            // Per-layer opacity
    zoom: f32,             // Zoom level
    rotation: f32,         // Per-layer rotation (radians)
    layer_depth: f32,      // Normalised layer depth [0,1] for 3D lighting
    beat_intensity: f32,   // Beat pulse strength [0,1], peaks on beat onset
    trefoil: f32,          // Trefoil modulation strength [0,1]
    theme: u32,            // Visual theme index
};

@group(2) @binding(0)
var<uniform> params: MandalaParams;

const PI: f32  = 3.141592653589793;
const TAU: f32 = 6.283185307179586;
const ASPECT: f32 = 1.55;           // WINDOW_WIDTH / WINDOW_HEIGHT
const MAX_ITER: i32 = 64;

// --- Colour helpers --------------------------------------------------------

// FFE palette — 8 accent colours with good saturation for compositing
// across transparent layers without washing out to white.
const PALETTE_SIZE: i32 = 8;
const PAL_TAUPE:   vec3<f32> = vec3(0.95, 0.75, 0.45); // warm amber
const PAL_TEAL:    vec3<f32> = vec3(0.05, 0.85, 0.70); // vivid teal
const PAL_BERRY:   vec3<f32> = vec3(0.95, 0.15, 0.50); // hot pink
const PAL_GOLD:    vec3<f32> = vec3(1.00, 0.80, 0.00); // bright gold
const PAL_OCEAN:   vec3<f32> = vec3(0.10, 0.60, 1.00); // electric blue
const PAL_CRIMSON: vec3<f32> = vec3(1.00, 0.10, 0.20); // vivid red
const PAL_BURNT:   vec3<f32> = vec3(1.00, 0.55, 0.00); // bright orange
const PAL_SLATE:   vec3<f32> = vec3(0.40, 0.20, 0.85); // deep violet

/// Look up a colour from the palette by floating-point index,
/// with smooth interpolation between adjacent entries.
fn palette(t: f32) -> vec3<f32> {
    let idx = ((t % 8.0) + 8.0) % 8.0;
    let i = i32(floor(idx));
    let f = idx - floor(idx);

    let a = palette_at(i % PALETTE_SIZE);
    let b = palette_at((i + 1) % PALETTE_SIZE);
    return mix(a, b, f);
}

// Theme palettes — keep in sync with NUM_THEMES in lib.rs and
// MandalaFacade::theme_name() in facade.rs.
fn palette_at(i: i32) -> vec3<f32> {
    if params.theme == 1u {
        // Cyberpunk
        switch i {
            case 0  { return vec3(1.00, 0.00, 0.30); } // neon pink
            case 1  { return vec3(0.00, 1.00, 1.00); } // cyan
            case 2  { return vec3(0.90, 0.10, 0.90); } // neon purple
            case 3  { return vec3(1.00, 1.00, 0.00); } // neon yellow
            case 4  { return vec3(0.10, 0.20, 1.00); } // deep blue
            case 5  { return vec3(1.00, 0.40, 0.00); } // bright orange
            case 6  { return vec3(0.00, 1.00, 0.40); } // matrix green
            default { return vec3(0.60, 0.00, 1.00); } // violet
        }
    } else if params.theme == 2u {
        // Synthwave
        switch i {
            case 0  { return vec3(0.99, 0.53, 0.00); } // sun orange
            case 1  { return vec3(0.95, 0.11, 0.61); } // laser pink
            case 2  { return vec3(0.44, 0.11, 0.91); } // grid purple
            case 3  { return vec3(0.12, 0.88, 0.96); } // grid cyan
            case 4  { return vec3(0.09, 0.11, 0.35); } // sky dark
            case 5  { return vec3(1.00, 0.83, 0.00); } // retro yellow
            case 6  { return vec3(0.85, 0.20, 0.40); } // magenta sunset
            default { return vec3(0.25, 0.05, 0.50); } // deep synth
        }
    } else if params.theme == 3u {
        // Ocean
        switch i {
            case 0  { return vec3(0.00, 0.15, 0.40); } // abyss
            case 1  { return vec3(0.00, 0.40, 0.60); } // deep blue
            case 2  { return vec3(0.05, 0.65, 0.75); } // reef blue
            case 3  { return vec3(0.20, 0.85, 0.70); } // aqua
            case 4  { return vec3(0.40, 0.95, 0.80); } // shoal light
            case 5  { return vec3(0.00, 0.30, 0.80); } // bright blue
            case 6  { return vec3(0.60, 1.00, 0.90); } // seafoam
            default { return vec3(0.10, 0.50, 0.70); } // mid water
        }
    } else if params.theme == 4u {
        // Noir (Grayscale + Gold)
        switch i {
            case 0  { return vec3(0.10, 0.10, 0.10); } 
            case 1  { return vec3(0.30, 0.30, 0.30); } 
            case 2  { return vec3(0.50, 0.50, 0.50); } 
            case 3  { return vec3(1.00, 0.80, 0.30); } // gold pop
            case 4  { return vec3(0.80, 0.80, 0.80); } 
            case 5  { return vec3(0.40, 0.40, 0.40); } 
            case 6  { return vec3(1.00, 0.90, 0.50); } // bright gold
            default { return vec3(0.20, 0.20, 0.20); } 
        }
    }

    // Default (0)
    switch i {
        case 0  { return PAL_TAUPE;   }
        case 1  { return PAL_TEAL;    }
        case 2  { return PAL_BERRY;   }
        case 3  { return PAL_GOLD;    }
        case 4  { return PAL_OCEAN;   }
        case 5  { return PAL_CRIMSON; }
        case 6  { return PAL_BURNT;   }
        default { return PAL_SLATE;   }
    }
}

/// Map a smooth iteration count to a palette colour.
/// Beat intensity shifts the palette for a colour-wash effect on beat.
fn colour_from_iter(smooth_i: f32) -> vec3<f32> {
    let beat_shift = params.beat_intensity * 2.0;
    let band = smooth_i * 0.35
             + params.hue_offset * f32(PALETTE_SIZE)
             + params.time * 0.15
             + beat_shift;
    return palette(band);
}

// --- Kaleidoscope ----------------------------------------------------------

/// Fold a 2D point into the first sector of an N-fold kaleidoscope.
fn kaleidoscope(p: vec2<f32>, n: f32) -> vec2<f32> {
    let sector = TAU / n;
    var angle = atan2(p.y, p.x);

    // Wrap angle into [0, TAU)
    angle = ((angle % TAU) + TAU) % TAU;

    // Fold into the first sector
    angle = angle % sector;

    // Reflect around sector midpoint for mirror symmetry
    if angle > sector * 0.5 {
        angle = sector - angle;
    }

    let r = length(p);
    return vec2(cos(angle), sin(angle)) * r;
}

// --- Trefoil modulation ----------------------------------------------------

/// Apply trefoil (3-fold symmetric) modulation to UV coordinates.
/// Distorts the radial distance by cos(3*theta), creating a clover-like
/// warping that interacts with the kaleidoscope fold.
/// Strength is pre-modulated by beat intensity on the CPU side so the
/// trefoil appears on each beat and fades with the exponential release.
fn trefoil_modulate(p: vec2<f32>, strength: f32) -> vec2<f32> {
    if strength <= 0.0 {
        return p;
    }
    let r = length(p);
    let theta = atan2(p.y, p.x);

    // 3-fold radial modulation with slow phase rotation
    let phase = params.time * 0.3;
    let modulation = 1.0 + strength * 0.3 * cos(3.0 * theta + phase);
    let new_r = r * modulation;

    return vec2(cos(theta), sin(theta)) * new_r;
}

// --- Julia set iteration ---------------------------------------------------

/// Run Julia iteration z = z^2 + c and return a smooth escape count.
fn julia(z_in: vec2<f32>, c: vec2<f32>) -> f32 {
    var z = z_in;
    var i: i32 = 0;
    for (; i < MAX_ITER; i = i + 1) {
        // z = z^2 + c  (complex multiply)
        let zx = z.x * z.x - z.y * z.y + c.x;
        let zy = 2.0 * z.x * z.y + c.y;
        z = vec2(zx, zy);

        if dot(z, z) > 64.0 {
            break;
        }
    }

    if i >= MAX_ITER {
        return -1.0; // inside the set
    }

    // Smooth iteration count (continuous colouring)
    let log_zn = log2(dot(z, z)) * 0.5;
    let nu     = log2(log_zn);
    return f32(i) + 1.0 - nu;
}

// --- 3D lighting helpers ---------------------------------------------------

/// Effective zoom including the beat pulse expansion.
fn effective_zoom() -> f32 {
    return params.zoom * (1.0 + params.beat_intensity * 0.15);
}

/// Compute the fractal "height" at a UV point for normal estimation.
fn fractal_height(uv_in: vec2<f32>, c: vec2<f32>) -> f32 {
    let ca = cos(params.rotation);
    let sa = sin(params.rotation);
    let rotated = vec2(uv_in.x * ca - uv_in.y * sa, uv_in.x * sa + uv_in.y * ca);
    let p_zoomed = rotated / effective_zoom();
    let p = trefoil_modulate(p_zoomed, params.trefoil);
    let folded = kaleidoscope(p, params.folds);
    let si = julia(folded, c);
    if si < 0.0 { return 0.0; }
    return si;
}

/// Estimate surface normal from the fractal heightfield using central differences.
fn estimate_normal(uv_in: vec2<f32>, c: vec2<f32>) -> vec3<f32> {
    let eps = 0.002;
    let hL = fractal_height(uv_in - vec2(eps, 0.0), c);
    let hR = fractal_height(uv_in + vec2(eps, 0.0), c);
    let hD = fractal_height(uv_in - vec2(0.0, eps), c);
    let hU = fractal_height(uv_in + vec2(0.0, eps), c);

    let height_scale = 0.15;
    return normalize(vec3(
        (hL - hR) * height_scale,
        (hD - hU) * height_scale,
        1.0,
    ));
}

// --- Fragment entry point --------------------------------------------------

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Normalised coordinates centred at origin, aspect-corrected
    let uv = (in.uv - 0.5) * vec2(ASPECT, 1.0);

    // Per-layer rotation with subtle beat-driven kick
    let beat_rot = params.beat_intensity * 0.05;
    let ca = cos(params.rotation + beat_rot);
    let sa = sin(params.rotation + beat_rot);
    let rotated = vec2(uv.x * ca - uv.y * sa, uv.x * sa + uv.y * ca);

    // Zoom with beat pulse (expands outward on beat)
    let p_zoomed = rotated / effective_zoom();

    // Trefoil modulation — 3-fold symmetric distortion before kaleidoscope
    let p = trefoil_modulate(p_zoomed, params.trefoil);

    // Kaleidoscopic fold
    let folded = kaleidoscope(p, params.folds);

    // Animate Julia c parameter — orbit widens on beat
    let orbit_speed = 0.12;
    let orbit_radius = 0.03 + params.beat_intensity * 0.02;
    let c = params.c + vec2(
        cos(params.time * orbit_speed) * orbit_radius,
        sin(params.time * orbit_speed * 1.3) * orbit_radius,
    );

    // Julia set iteration
    let smooth_i = julia(folded, c);

    if smooth_i < 0.0 {
        // Inside the set — fully transparent (let layers beneath show)
        return vec4(0.0, 0.0, 0.0, 0.0);
    }

    let base_rgb = colour_from_iter(smooth_i) * 1.4;

    // --- 3D lighting ---
    // Light direction orbits slowly; each layer gets a depth-offset angle
    let light_angle = params.time * 0.2 + params.layer_depth * PI * 0.5;
    let light_dir = normalize(vec3(cos(light_angle) * 0.6, sin(light_angle) * 0.6, 1.0));

    // Estimate surface normal from fractal heightfield
    let normal = estimate_normal(uv, c);

    // Diffuse (Lambert)
    let ndotl = max(dot(normal, light_dir), 0.0);
    let ambient = 0.35;
    let diffuse = ambient + (1.0 - ambient) * ndotl;

    // Specular (Blinn-Phong)
    let view_dir = vec3(0.0, 0.0, 1.0);
    let half_dir = normalize(light_dir + view_dir);
    let spec = pow(max(dot(normal, half_dir), 0.0), 32.0);
    let specular_color = vec3(1.0, 1.0, 1.0) * spec * 0.4;

    // Rim light — glow at edges perpendicular to camera
    let rim = 1.0 - max(dot(normal, view_dir), 0.0);
    let rim_glow = pow(rim, 3.0) * 0.3;
    let rim_color = base_rgb * rim_glow;

    var lit_rgb = base_rgb * diffuse + specular_color + rim_color;

    // --- Beat reactivity ---
    // Brightness boost on beat
    let beat_boost = 1.0 + params.beat_intensity * 0.8;
    lit_rgb = lit_rgb * beat_boost;

    // Centre flash — subtle additive white pulse at origin
    let flash_radius = params.beat_intensity * 0.3;
    let flash = smoothstep(flash_radius, 0.0, length(uv)) * params.beat_intensity * 0.15;
    lit_rgb = lit_rgb + vec3(flash, flash, flash);

    // Radial vignette for soft edges
    let dist = length(uv);
    let vignette = smoothstep(1.2, 0.2, dist);

    // Fade out pixels far from the set boundary
    let boundary = smoothstep(55.0, 3.0, smooth_i) * smoothstep(0.2, 1.5, smooth_i);
    let a = params.alpha * vignette * boundary;

    // Discard truly invisible pixels
    if a < 0.003 {
        return vec4(0.0, 0.0, 0.0, 0.0);
    }

    return vec4(lit_rgb, a);
}
