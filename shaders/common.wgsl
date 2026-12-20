// Right-handed world, metres. Values remain linear HDR until film.wgsl.
struct Frame {
    vp:mat4x4f, solar:mat4x4f, mirror:mat4x4f,
    eye:vec4f, front:vec4f, right:vec4f, up:vec4f,
    display:vec4f, weather:vec4f, mode:vec4f,
    cars:array<vec4f,2>, params:vec4f
}
@group(0) @binding(0) var<uniform> frame:Frame;
@group(0) @binding(1) var<uniform> pass_info:vec4u;
const PI=3.14159265;
const ROAD=-0.115;
const COOL=vec3f(0.72,0.83,1.0);
const SKY=vec3f(0.044,0.060,0.089);
fn day()->bool{return frame.mode.x>0.5;}
fn wet()->f32{return frame.mode.z;}
fn time()->f32{return frame.display.z;}
fn sat(x:f32)->f32{return clamp(x,0.,1.);}
fn sq(x:f32)->f32{return x*x;}
fn hash12(p:vec2f)->f32{
    let a=fract(p.xyx*vec3f(.1031,.1030,.0973));
    let b=a+dot(a,a.yzx+33.33);
    return fract((b.x+b.y)*b.z);
}
fn hash22(p:vec2f)->vec2f{
    let a=fract(p.xyx*vec3f(.1031,.1030,.0973));
    let b=a+dot(a,a.yzx+33.33);
    return fract((b.xx+b.yz)*b.zy);
}
fn noise(p:vec2f)->f32{
    let q=floor(p);let f=fract(p);let s=f*f*(3.-2.*f);
    return mix(mix(hash12(q),hash12(q+vec2f(1,0)),s.x),
        mix(hash12(q+vec2f(0,1)),hash12(q+1.),s.x),s.y);
}
fn rotate(p:vec2f,a:f32)->vec2f{
    let c=cos(a);let s=sin(a);
    return vec2f(p.x*c+p.y*s,-p.x*s+p.y*c);
}
struct Quad{@builtin(position) pos:vec4f,@location(0) uv:vec2f}
fn screen_triangle(id:u32)->Quad{
    let u=vec2f(f32((id<<1u)&2u),f32(id&2u));
    return Quad(vec4f(u*vec2f(2.,-2.)+vec2f(-1.,1.),1.,1.),u);
}
@vertex fn fullscreen(@builtin(vertex_index) id:u32)->Quad{return screen_triangle(id);}
fn ray(uv:vec2f)->vec3f{
    let q=(uv*2.-1.)*vec2f(frame.right.w,-frame.up.w);
    return normalize(frame.front.xyz+q.x*frame.right.xyz+q.y*frame.up.xyz);
}
fn screen(q:vec4f)->vec2f{return q.xy/q.w*vec2f(.5,-.5)+.5;}
fn output_rgb(c:vec3f)->vec3f{
    if frame.display.w>.5{
        return select(pow((c+.055)/1.055,vec3f(2.4)),c/12.92,c<=vec3f(.04045));
    }
    return c;
}
fn head(i:u32)->vec3f{
    let car=frame.cars[i/2u];
    return car.xyz+vec3f(select(-.655,.655,(i&1u)==1u),.725,2.275);
}
fn lamp_color(i:u32)->vec3f{
    return select(vec3f(.975,1.,.86),vec3f(.53,.658,1.),i>=2u)*frame.cars[i/2u].w*frame.weather.z;
}
fn projector(d:vec3f)->vec4f{
    return vec4f(d.x/2.08,d.y/.68,(d.z-.11)*1.00168,d.z);
}
// Broad low-beam skirt plus asymmetric cut-off above the optical axis.
fn beam(d:vec3f)->f32{
    let s=d.xy/max(d.z,.05);
    let skirt=exp2(-1.28*s.x*s.x-17.*s.y*s.y);
    let focused=exp2(-7.3*sq(s.x)-113.*sq(s.y+.035));
    let shoulder=exp2(-6.7*sq(s.x+.798)-49.*sq(s.y+.124));
    return smoothstep(.01,.43,d.z)*(1.-smoothstep(55.,65.,d.z))*
        (skirt*.41+focused*1.10+shoulder*.47)*(1.-.89*smoothstep(.005,.16,s.y));
}
fn shadow_test(tex:texture_depth_2d,cmp:sampler_comparison,p:vec3f,i:u32)->f32{
    let d=p-head(i);
    let q=projector(d);
    var uv=screen(q);
    var z=q.z/q.w-.00010/max(1.,q.w*.24);
    if day(){
        let s=frame.solar*vec4f(p,1.);
        uv=screen(s);z=s.z-.00034;
    }
    if any(uv<vec2f(.0005)) || any(uv>vec2f(.9995)) || z<0. || z>=1. {return 1.;}
    if !day(){uv=(uv+vec2f(f32(i%2u),f32(i/2u)))*.5;}
    return textureSampleCompareLevel(tex,cmp,uv,z);
}
fn sky_color(d:vec3f)->vec3f{
    let h=clamp(d.y,0.,1.);
    if day(){
        let n=noise(d.xz/max(.08,h+.15)*1.4);
        return mix(vec3f(.89,.91,.92),vec3f(.29,.43,.61),sqrt(h))*(.87+.25*n)
            +pow(sat(dot(d,frame.params.xyz)),25.)*vec3f(.95,.81,.65);
    }
    return mix(vec3f(.029,.037,.055),vec3f(.007,.012,.026),sqrt(h));
}
fn extinction(d:f32)->f32{
    return exp(-d*select(.004+frame.weather.y*.021,.0018+frame.weather.y*.006,day()));
}
fn haze()->vec3f{return select(vec3f(.005,.007,.012),vec3f(.7,.77,.86),day());}
