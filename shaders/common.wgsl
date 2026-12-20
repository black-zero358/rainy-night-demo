struct Frame {
    display: vec4f,       // dimensions, playback time, sRGB surface
    camera: vec4f,        // optical centre, pixel pitch, roll
    look: vec4f,          // rain, fog, headlights, exposure
    lamps: array<vec4f, 4>,  // projected x, y, f/z, entrance pupil visibility
    power: vec4f,         // front lights, taillights, exposure recovery
    timing: vec4f,        // continuous car time, ray count, car presence
}
@group(0) @binding(0) var<uniform> frame: Frame;

const FILM = vec2f(1920.0,1080.0);
const ORIGIN = vec2f(989.0,122.0);
const FOCAL = 1510.0;
const EYE = 1.52;
const WARM = vec3f(1.0, 1.0, 0.90);
const COOL = vec3f(0.715, 0.805, 1.0);

fn sq(x:f32)->f32 { return x*x; }
fn bell(p:vec2f)->f32 { return exp2(-dot(p,p)); }
fn hash12(p:vec2f)->f32 {
    var a = fract(p.xyx*vec3f(0.1031,0.1030,0.0973));
    a += dot(a, a.yzx+33.33);
    return fract((a.x+a.y)*a.z);
}
fn noise(p:vec2f)->f32 {
    let ip = floor(p);
    let q = fract(p);
    let v = q*q*(3.0-2.0*q);
    return mix(mix(hash12(ip),hash12(ip+vec2f(1.0,0.0)),v.x),
        mix(hash12(ip+vec2f(0.0,1.0)),hash12(ip+1.0),v.x), v.y);
}

fn film_xy(device_pixel:vec2f)->vec2f {
    let local = (device_pixel-frame.display.xy*0.5)*frame.camera.z;
    return frame.camera.xy + local + vec2f(-local.y,local.x)*frame.camera.w;
}
fn clip_xy(p:vec2f)->vec2f {
    let d = p-frame.camera.xy;
    return (d+vec2f(d.y,-d.x)*frame.camera.w)*vec2f(2.0,-2.0)/(frame.camera.z*frame.display.xy);
}
fn output_rgb(rgb:vec3f)->vec3f {
    if (frame.display.w > 0.5) {
        return select(rgb/12.92,pow((max(rgb,vec3f(0.0))+0.055)/1.055,vec3f(2.4)),rgb>vec3f(0.04045));
    }
    return rgb;
}
struct Quad {
    @builtin(position) pos:vec4f,
    @location(0) uv:vec2f,
}
@vertex fn fullscreen(@builtin(vertex_index) id:u32)->Quad {
    var o:Quad;
    o.uv = vec2f(f32((id<<1u)&2u),f32(id&2u));
    o.pos = vec4f(o.uv*vec2f(2.0,-2.0)+vec2f(-1.0,1.0),0.0,1.0);
    return o;
}
